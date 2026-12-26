//! The window: track list, map, tools.
mod backgrounds;
mod objects;
mod play;
mod race;
mod recent;
mod road;
mod tracks;

use self::backgrounds::{SkyEditor, Strip};
use self::play::Play;
use self::race::Grab;
use self::tracks::{Page, Section};
use crate::cli;
use crate::ui::{self as look, ACCENT, BAD, CARD, GOOD, LINE, MUTED, ON_ACCENT, PANEL, RAISED, TEXT, WARN};
use egui::{Align, Align2, Color32, ColorImage, FontId, Frame, Key, Layout, Margin, Modifiers, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2, pos2, vec2};
use egui_phosphor::regular as icon;
use smk_core::arena::{self, Arena, Gate, NAME_MAX, SHINE, ZONES_MAX, Zone};
use smk_core::background::{self, Sky};
use smk_core::battle;
use smk_core::borders::{Borders, Lessons};
use smk_core::coast::{self, Coast};
use smk_core::doc::{Doc, History, Stamp, Symmetry, span};
use smk_core::extra::{self, Extra, Moved};
use smk_core::level::{self, Issue, Level, SIZE, Severity};
use smk_core::menus::Menu;
use smk_core::rom::{Contents, Rom};
use smk_core::elements::{Element, Kit};
use smk_core::route;
use smk_core::theme::{self, BEACH, Theme};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Id {
    Arena,
    /// Added to the game; the number only lives in the editor.
    Added(usize),
    Track(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Tracks,
    Backgrounds,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    Pencil,
    Rectangle,
    Fill,
    Select,
    Objects,
    Items,
    Road,
    Path,
    Starts,
    Gates,
    Zones,
}

impl Tool {
    const ALL: [(Tool, &'static str, Key, &'static str, &'static str); 11] = [
        (Tool::Pencil, "Pencil", Key::B, "Paint with the brush. Right click: pick the tile.", icon::PENCIL_SIMPLE),
        (Tool::Rectangle, "Rectangle", Key::R, "Fill a rectangle with the brush. Right click: pick the tile.", icon::SQUARE),
        (Tool::Fill, "Fill", Key::F, "Fill an area of identical tiles. Right click: pick the tile.", icon::PAINT_BUCKET),
        (Tool::Select, "Select", Key::S, "Select a rectangle, then copy it as a brush (Ctrl+C).", icon::SELECTION),
        (Tool::Objects, "Objects", Key::O, "Puddles, oil, bumps, holes, walls... ready to lay. Click: lay. Right click: remove.", icon::SHAPES),
        (Tool::Items, "Items", Key::I, "Click: add. Drag: move. Right click: delete.", icon::QUESTION),
        (Tool::Road, "Road", Key::D, "Draw the road with a few dots: the whole track is made from it.", icon::ROAD_HORIZON),
        (Tool::Path, "Computer karts", Key::P, "The path that the computer karts follow, and their speed.", icon::PATH),
        (Tool::Starts, "Starts", Key::T, "Drag the starts and the finish line.", icon::FLAG_CHECKERED),
        (Tool::Gates, "Gates", Key::G, "Gate Rush. Click: add. Drag: move. Q / E: turn. Right click: delete.", icon::FLAG_PENNANT),
        (Tool::Zones, "Rescue", Key::L, "Where Lakitu drops the karts. Drag on the map: new zone. Drag the dot: drop point. Right click: delete.", icon::LIFEBUOY),
    ];
    /// The additional arena has its own rescue zones, and the starts of Battle Map 2.
    fn is_for(self, id: Id) -> bool {
        match self {
            Tool::Zones => id == Id::Arena,
            Tool::Road | Tool::Path | Tool::Starts => id != Id::Arena,
            _ => true,
        }
    }
}

/// What the pressed mouse button is doing. Positions in tiles.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    None,
    Paint((i32, i32)),
    Rectangle((i32, i32)),
    Select((i32, i32)),
    Item(usize, (i32, i32)),
    Gate(usize),
    Zone((i32, i32)),
    Drop(usize),
    Route(Grab),
    /// Dot of the road
    Point(usize),
}

#[derive(Clone)]
enum Ask {
    Open(Option<PathBuf>),
    Quit,
    RemoveArena,
    AddTrack,
    AddArena,
    RemoveTrack(Id),
    RemoveSky(u8),
    /// No emulator core was found.
    Emulator,
    About,
}

/// What was done with a card of the list
enum Deed {
    Move(Id, usize),
    TakeOut(Id),
    Rename(Id),
}

/// Name typed on a card of the list
struct Renaming {
    id: Id,
    text: String,
    /// The field had the keyboard.
    started: bool,
}

struct Skin {
    theme: Theme,
    /// The 256 tiles, 16 per row.
    sheet: TextureHandle,
    /// The first tile, which the game repeats around the map.
    outside: TextureHandle,
    /// Mean colour of each tile, for the thumbnails.
    mean: Vec<Color32>,
}

struct Project {
    path: PathBuf,
    rom: Rom,
    tracks: Vec<(String, Vec<(usize, String)>)>,
    /// Item codes found in the game, by size and pattern.
    codes: Vec<u8>,
    docs: BTreeMap<Id, Doc>,
    /// By theme and background
    skins: HashMap<(u8, u8), Skin>,
    /// Landscapes, read when they are first shown.
    skies: BTreeMap<u8, History<Sky>>,
    /// Ready-made objects by theme
    kits: HashMap<u8, std::rc::Rc<Kit>>,
    strips: HashMap<u8, Strip>,
    /// Background of each track in the ROM
    backgrounds: Vec<u8>,
    /// Small pictures of the track list, with the revision they show.
    thumbs: HashMap<Id, (u64, TextureHandle)>,
    arena_in_rom: bool,
    /// Places in the menus: the races, the arenas; the same as they are in the ROM
    menus: [Menu<Id>; 2],
    menus_in_rom: [Menu<Id>; 2],
    /// Added tracks and landscapes that the ROM holds
    added_in_rom: BTreeSet<Id>,
    skies_in_rom: BTreeSet<u8>,
    next_added: usize,
    /// Place chosen for the next addition
    wanted: Option<usize>,
    /// Kinds of ground for the roads, by theme
    grounds: HashMap<u8, tracks::Grounds>,
    /// Added landscapes as the ROM in memory has them
    synced: HashMap<u8, u64>,
    /// Why the additional arena cannot be edited in this ROM.
    arena_error: Option<String>,
}

impl Project {
    fn open(path: &Path) -> Result<Project, String> {
        let rom = cli::load(path)?;
        let mut codes = BTreeSet::new();
        let mut themes = BTreeSet::from([BEACH]);
        let mut backgrounds = Vec::new();
        for id in 0..rom.tables.tracks {
            let level = rom.track(id)?;
            codes.extend(level.items.iter().map(|i| i.code));
            themes.insert(level.theme);
            backgrounds.push(level.background);
        }
        for t in themes {
            theme::load(&rom, t, t)?;
        }
        let mut docs = BTreeMap::new();
        let mut arena_error = None;
        match rom.arena() {
            Ok(Some(a)) => {
                docs.insert(Id::Arena, Doc::arena(a, true));
            }
            Ok(None) => {}
            Err(e) => arena_error = Some(e),
        }
        let arena_in_rom = !docs.is_empty();
        let list = level::track_list(rom.kind);
        for (k, e) in rom.extras.iter().enumerate() {
            theme::load(&rom, e.level.theme, e.level.background)?;
            docs.insert(Id::Added(k), Doc::added(e.clone(), true));
        }
        // The added landscapes may change their numbers: the tracks that show them are always written again.
        for (n, _) in backgrounds.iter().enumerate().filter(|b| background::custom_index(*b.1).is_some()) {
            docs.insert(Id::Track(n), Doc::track(rom.track(n)?));
        }
        let skies: BTreeMap<u8, History<Sky>> = rom.landscapes.iter().enumerate().map(|(k, s)| (background::custom(k), History::new(s.clone(), true))).collect();
        let added_in_rom = docs.keys().copied().filter(|i| matches!(i, Id::Added(_))).collect();
        let (skies_in_rom, next_added) = (skies.keys().copied().collect(), rom.extras.len());
        let menus = tracks::menus(&rom);
        Ok(Project { menus_in_rom: menus.clone(), menus, added_in_rom, skies_in_rom, next_added, wanted: None, grounds: HashMap::new(), synced: HashMap::new(), path: path.into(), rom, tracks: list, codes: codes.into_iter().collect(), docs, skins: HashMap::new(), skies, kits: HashMap::new(), strips: HashMap::new(), backgrounds, thumbs: HashMap::new(), arena_in_rom, arena_error })
    }

    fn load(&mut self, id: Id, ctx: &egui::Context) -> Result<(), String> {
        if let Id::Track(n) = id
            && !self.docs.contains_key(&id)
        {
            self.docs.insert(id, Doc::track(self.rom.track(n)?));
        }
        let level = &self.docs.get(&id).ok_or("no such arena")?.now.level;
        self.load_skin((level.theme, level.background), ctx)
    }

    fn load_skin(&mut self, t: (u8, u8), ctx: &egui::Context) -> Result<(), String> {
        if self.skins.contains_key(&t) {
            return Ok(());
        }
        let theme = theme::load(&self.rom, t.0, t.1)?;
        let mut img = ColorImage::filled([128, 128], Color32::BLACK);
        let mut mean = Vec::new();
        for (n, tile) in theme.tiles.iter().enumerate() {
            for (k, c) in tile.iter().enumerate() {
                img.pixels[(n / 16 * 8 + k / 8) * 128 + n % 16 * 8 + k % 8] = Color32::from_rgb(c[0], c[1], c[2]);
            }
            let m = [0, 1, 2].map(|k| (tile.iter().map(|c| c[k] as u32).sum::<u32>() / 64) as u8);
            mean.push(Color32::from_rgb(m[0], m[1], m[2]));
        }
        let sheet = ctx.load_texture("theme", img, TextureOptions::NEAREST);
        let first = theme.tiles[0].iter().map(|c| Color32::from_rgb(c[0], c[1], c[2]).gamma_multiply(0.62).to_opaque()).collect();
        let repeat = TextureOptions { wrap_mode: egui::TextureWrapMode::Repeat, ..TextureOptions::NEAREST };
        let outside = ctx.load_texture("outside", ColorImage::new([8, 8], first), repeat);
        self.skins.insert(t, Skin { theme, sheet, outside, mean });
        Ok(())
    }

    fn thumbnail(&mut self, id: Id, ctx: &egui::Context) -> Option<egui::TextureId> {
        let revision = self.docs.get(&id).map_or(0, |d| d.revision);
        if let Some((r, t)) = self.thumbs.get(&id)
            && *r == revision
        {
            return Some(t.id());
        }
        let level = match (self.docs.get(&id), id) {
            (Some(d), _) => d.now.level.clone(),
            (None, Id::Track(n)) => self.rom.track(n).ok()?,
            _ => return None,
        };
        self.load_skin((level.theme, level.background), ctx).ok()?;
        let mean = &self.skins[&(level.theme, level.background)].mean;
        let px = level.with_items(&self.rom).into_iter().map(|t| mean[t as usize]).collect();
        let t = ctx.load_texture("thumbnail", ColorImage::new([SIZE, SIZE], px), TextureOptions::LINEAR);
        let shown = t.id();
        self.thumbs.insert(id, (revision, t));
        Some(shown)
    }

    fn title(&self, id: Id) -> String {
        match id {
            Id::Arena => self.docs.get(&id).map_or(String::new(), |d| d.now.name.trim().into()),
            Id::Added(_) => self.docs.get(&id).map_or(String::new(), |d| d.now.name.trim().into()),
            Id::Track(n) => self.tracks.iter().flat_map(|g| &g.1).find(|t| t.0 == n).map_or(String::new(), |t| t.1.clone()),
        }
    }
    fn is_modified(&self) -> bool {
        self.docs.values().any(|d| d.is_modified()) || self.skies.values().any(|s| s.is_modified()) || self.arena_in_rom != self.docs.contains_key(&Id::Arena) || self.added_in_rom != self.added().into_iter().collect() || self.skies_in_rom != self.own_skies().into_iter().collect() || self.menus != self.menus_in_rom
    }
    fn check(&self, id: Id) -> Vec<Issue> {
        let doc = &self.docs[&id];
        let Ok(th) = theme::load(&self.rom, doc.now.level.theme, doc.now.level.background) else { return vec![] };
        let level = &doc.now.level;
        let mut out = if id == Id::Arena { arena::check(&doc.now, &self.arena_starts(), &self.rom, &th) } else if self.is_added_arena(id) { battle::check(level, &doc.now.gates, &self.rom, &th) } else { level::check(level, &self.rom, &th) };
        if smk_core::background::clash(&self.rom, level.theme, level.background).unwrap_or(false) {
            out.push(Issue::warning("The ground needs some colours of this background: it will not look quite the same in the game. Test the track to see it.", None));
        }
        if doc.now.extra.is_some() {
            out.extend(extra::check_name(&doc.now.name).err().map(|e| Issue::error(capital(&e), None)));
        }
        let Some(n) = self.base(id).filter(|_| !self.is_added_arena(id)) else { return out };
        out.extend(route::check(level, &th));
        let fall = |map: &[u8]| map.iter().position(|&t| theme::is_fall(th.surface[t as usize]));
        if let (Some(i), Ok(old)) = (fall(&doc.now.level.map), self.rom.track(n))
            && fall(&old.map).is_none()
        {
            let text = if id == Id::Track(n) { "This track had no deep water or void: Lakitu may put the karts back in the wrong place" } else { "The track chosen for the music and the obstacles has no deep water or void: Lakitu may put the karts back in the wrong place" };
            out.push(Issue::warning(text, Some(((i % SIZE) as i32, (i / SIZE) as i32))));
        }
        out
    }
    /// The additional arena starts like Battle Map 2, whose number it shares.
    fn arena_starts(&self) -> Vec<(i32, i32)> {
        let map2 = arena::TRACK;
        let starts = |d: &Doc| d.now.level.route.starts;
        self.docs.get(&Id::Track(map2)).map(starts).or_else(|| self.rom.track(map2).ok().map(|l| l.route.starts)).map_or(vec![], |s| s.karts())
    }
    /// Number of tracks and arenas that show a landscape
    fn users(&self, t: u8) -> usize {
        let tracks = self.backgrounds.iter().enumerate().filter(|&(n, &b)| self.docs.get(&Id::Track(n)).map_or(b, |d| d.now.level.background) == t);
        let others = self.docs.iter().filter(|(id, d)| !matches!(id, Id::Track(_)) && d.now.level.background == t);
        tracks.count() + others.count()
    }
    /// The new ROM, with every change or, to test it, only one track shown with this background.
    fn build(&self, only: Option<(Id, u8)>) -> Result<Vec<u8>, String> {
        let wanted = |id: Id| only.is_none_or(|o| o.0 == id);
        let mut errors = Vec::new();
        for (&id, doc) in self.docs.iter().filter(|d| wanted(*d.0)) {
            if doc.is_modified() || !matches!(id, Id::Track(_)) {
                let bad = self.check(id).into_iter().filter(|i| i.severity == Severity::Error);
                errors.extend(bad.map(|i| format!("{}: {}", self.title(id), i.text)));
            }
        }
        if !errors.is_empty() {
            return Err(format!("Fix these problems first:\n\n{}", errors.join("\n")));
        }
        let mut docs: BTreeMap<Id, Arena> = self.docs.iter().filter(|d| wanted(*d.0)).map(|(id, d)| (*id, d.now.clone())).collect();
        if let Some((id, background)) = only
            && let Some(d) = docs.get_mut(&id)
        {
            d.level.background = background;
        }
        // The numbers of the added landscapes follow one another in the ROM. One track to test: they stay as they are.
        let own = self.own_skies();
        let landscapes: Vec<Sky> = if only.is_some() { self.rom.landscapes.clone() } else { own.iter().map(|t| self.skies[t].now.clone()).collect() };
        for d in docs.values_mut().filter(|_| only.is_none()) {
            if background::custom_index(d.level.background).is_some() {
                d.level.background = own.iter().position(|t| *t == d.level.background).map_or(d.level.theme, background::custom);
            }
        }
        let tracks: Vec<_> = docs.iter().filter_map(|(id, d)| if let Id::Track(n) = id { Some((*n, &d.level)) } else { None }).collect();
        // One track to test: at the first place, all the others being those of the game.
        let extras: Vec<Extra> = docs.iter().filter_map(|(id, d)| {
            let e = d.extra?;
            let slot = if only.is_some() { 0 } else { self.menu_of(*id).place(*id)? };
            Some(Extra { name: d.name.clone(), slot, base: e.base, obstacles: e.obstacles, level: d.level.clone(), gates: d.gates.clone() })
        }).collect();
        let places = self.menus.iter().filter(|_| only.is_none()).flat_map(|m| m.entries());
        let moved: Vec<_> = places.filter_map(|(slot, id)| if let Id::Track(track) = id { Some(Moved { slot, track }) } else { None }).collect();
        let skies: Vec<_> = self.skies.iter().filter(|s| background::custom_index(*s.0).is_none()).map(|(t, s)| (*t, &s.now)).collect();
        self.rom.build(Contents { tracks: &tracks, arena: docs.get(&Id::Arena), skies: &skies, extras: &extras, moved: &moved, landscapes: &landscapes })
    }
}

/// Something long, computed beside the interface for a track as it was
struct Job {
    id: Id,
    level: Level,
    result: Receiver<Result<Done, String>>,
}
enum Done {
    Coast(Coast),
    Borders(Borders),
    Road(Box<Level>, Vec<(i32, i32)>),
    /// Ready-made tracks
    Models(Vec<(usize, Level)>),
    /// Arenas, with the number of their landscape in the gallery
    Arenas(Vec<(Extra, Option<usize>)>),
}

pub struct App {
    project: Option<Project>,
    current: Id,
    tab: Tab,
    sky: SkyEditor,
    /// The game, when testing a track.
    play: Option<Play>,
    muted: bool,
    tool: Tool,
    stamp: Stamp,
    size: i32,
    symmetry: Symmetry,
    code: u8,
    object: Option<Element>,
    /// Draw oil, zippers and jump bars in the map rather than as items.
    draw_items: bool,
    /// Moving the grid also moves the finish line.
    line_follows: bool,
    /// Test against the computer karts
    prix: bool,
    gate_set: usize,
    /// Selected gate or zone.
    picked: Option<usize>,
    selection: Option<((i32, i32), (i32, i32))>,
    drag: Drag,
    palette_from: Option<(i32, i32)>,
    show_items: bool,
    show_surfaces: bool,
    show_grid: bool,
    show_outside: bool,
    show_starts: bool,
    /// Screen points per tile, and position of the upper left corner of the map.
    zoom: f32,
    origin: Vec2,
    fit: bool,
    map: Option<TextureHandle>,
    map_key: Option<(Id, u64, bool, bool)>,
    issues: Vec<Issue>,
    job: Option<Job>,
    ask: Option<Ask>,
    error: Option<String>,
    /// Message shown over the map for a few seconds, and when it appeared.
    status: String,
    toast: Option<(String, f64)>,
    search: String,
    /// The list shows the arenas, not the races.
    battles: bool,
    /// Bring the current track into view in the list.
    reveal: bool,
    renaming: Option<Renaming>,
    /// ROMs opened before, the last one first
    recent: Vec<PathBuf>,
    quit: bool,
    smoke: Option<u32>,
}

/// Transparent colour of each kind of ground.
fn surface_color(s: u8) -> Color32 {
    match s {
        _ if theme::is_wall(s) => Color32::from_rgb(230, 40, 40),
        _ if theme::is_fall(s) => Color32::from_rgb(120, 0, 200),
        0x5c => Color32::from_rgb(0, 200, 230),
        _ if theme::is_road(s) => Color32::from_rgb(60, 200, 60),
        0x52..=0x5e => Color32::from_rgb(230, 170, 30),
        _ => Color32::from_rgb(240, 240, 80),
    }
}

fn degrees(angle: u16) -> f32 {
    angle as f32 * 360.0 / 65536.0
}
fn from_degrees(d: f32) -> u16 {
    (d.rem_euclid(360.0) * 65536.0 / 360.0).round() as u32 as u16
}

impl App {
    pub fn new(cc: &eframe::CreationContext, rom: Option<PathBuf>, smoke: bool) -> App {
        look::setup(&cc.egui_ctx);
        let mut app = App {
            project: None,
            current: Id::Arena,
            tab: Tab::Tracks,
            sky: SkyEditor::default(),
            play: None,
            muted: false,
            tool: Tool::Pencil,
            stamp: Stamp::one(0x17),
            size: 1,
            symmetry: Symmetry::None,
            code: 0,
            object: None,
            draw_items: false,
            line_follows: true,
            prix: true,
            gate_set: 0,
            picked: None,
            selection: None,
            drag: Drag::None,
            palette_from: None,
            show_items: true,
            show_surfaces: false,
            show_grid: false,
            show_outside: true,
            show_starts: true,
            zoom: 6.0,
            origin: Vec2::ZERO,
            fit: true,
            map: None,
            map_key: None,
            issues: vec![],
            job: None,
            recent: recent::list(),
            ask: None,
            error: None,
            status: String::new(),
            toast: None,
            search: String::new(),
            battles: false,
            reveal: false,
            renaming: None,
            quit: false,
            smoke: smoke.then_some(0),
        };
        if let Some(p) = rom {
            app.open(&p, &cc.egui_ctx);
        }
        app
    }

    fn open(&mut self, path: &Path, ctx: &egui::Context) {
        match Project::open(path) {
            Ok(p) => {
                self.status = format!("{} opened", p.rom.kind.label());
                let first = if let Some(id) = p.added().first() { *id } else if p.docs.contains_key(&Id::Arena) { Id::Arena } else { p.first(false) };
                self.error = p.arena_error.clone();
                self.project = Some(p);
                self.job = None;
                self.recent = recent::add(path);
                self.map_key = None;
                self.sky = SkyEditor::default();
                self.go(first, ctx);
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn go(&mut self, id: Id, ctx: &egui::Context) {
        let Some(p) = &mut self.project else { return };
        if let Some(d) = p.docs.get_mut(&self.current) {
            d.end();
        }
        if let Err(e) = p.load(id, ctx) {
            self.error = Some(e);
            return;
        }
        self.current = id;
        self.renaming = None;
        self.battles = !p.is_race(id);
        self.reveal = true;
        self.sky.theme = p.docs[&id].now.level.background;
        self.picked = None;
        self.selection = None;
        self.drag = Drag::None;
        if !self.can_use(self.tool) {
            self.tool = Tool::Pencil;
        }
    }

    /// Roads are only drawn for races.
    fn can_use(&self, t: Tool) -> bool {
        let Some(p) = &self.project else { return false };
        t.is_for(self.current)
            && match t {
                Tool::Road => p.is_race(self.current),
                Tool::Gates => p.has_gates(self.current),
                _ => true,
            }
    }

    /// The pictures of the current theme and background, which an edit may have changed.
    fn ensure_skin(&mut self, ctx: &egui::Context) {
        let current = self.current;
        if let Some(p) = &mut self.project
            && let Err(e) = p.load(current, ctx)
        {
            self.error = Some(e);
        }
    }

    fn doc(&mut self) -> Option<&mut Doc> {
        self.project.as_mut()?.docs.get_mut(&self.current)
    }

    // ---- files

    fn ask_open(&mut self, path: Option<PathBuf>, ctx: &egui::Context) {
        if self.project.as_ref().is_some_and(Project::is_modified) {
            self.ask = Some(Ask::Open(path));
        } else {
            self.do_open(path, ctx);
        }
    }
    fn do_open(&mut self, path: Option<PathBuf>, ctx: &egui::Context) {
        let path = path.or_else(|| rfd::FileDialog::new().set_title("Open a Super Mario Kart ROM").add_filter("SNES ROM", &["sfc", "smc", "SFC", "SMC"]).pick_file());
        if let Some(p) = path {
            self.open(&p, ctx);
        }
    }

    fn export(&mut self, patch: bool) {
        let Some(p) = &mut self.project else { return };
        p.docs.values_mut().for_each(|d| d.end());
        p.skies.values_mut().for_each(|s| s.end());
        let new = match p.build(None) {
            Ok(n) => n,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let ext = if patch { "ips" } else { "sfc" };
        let stem = p.path.file_stem().unwrap_or_default().to_string_lossy();
        let name = format!("{stem} (edited).{ext}");
        let mut dialog = rfd::FileDialog::new().set_title(if patch { "Export an IPS patch" } else { "Export a new ROM" });
        dialog = dialog.add_filter(if patch { "IPS patch" } else { "SNES ROM" }, &[ext]).set_file_name(name);
        if let Some(dir) = p.path.parent() {
            dialog = dialog.set_directory(dir);
        }
        let Some(mut out) = dialog.save_file() else { return };
        if !out.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) {
            out.as_mut_os_string().push(format!(".{ext}"));
            if out.exists() {
                self.error = Some(format!("{} already exists: choose another name.", out.display()));
                return;
            }
        }
        match cli::save(&p.path, &p.rom, new, &out) {
            Ok(()) => {
                p.docs.values_mut().for_each(|d| d.mark_saved());
                p.skies.values_mut().for_each(|s| s.mark_saved());
                p.arena_in_rom = p.docs.contains_key(&Id::Arena);
                p.added_in_rom = p.added().into_iter().collect();
                p.skies_in_rom = p.own_skies().into_iter().collect();
                p.menus_in_rom = p.menus.clone();
                self.status = format!("{} written", out.file_name().unwrap_or_default().to_string_lossy());
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn import_map(&mut self) {
        let Some(path) = rfd::FileDialog::new().set_title("Import a map").add_filter("Track map", &["mkt", "MKT", "map"]).pick_file() else { return };
        match cli::read_map(&path) {
            Ok(map) => {
                if let Some(d) = self.doc() {
                    d.edit(|a| a.level.map = map);
                }
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn save_view(&mut self, picture: bool) {
        let Some(p) = &self.project else { return };
        let doc = &p.docs[&self.current];
        let ext = if picture { "png" } else { "mkt" };
        let name = format!("{}.{ext}", p.title(self.current));
        let Some(out) = rfd::FileDialog::new().add_filter(ext, &[ext]).set_file_name(name).save_file() else { return };
        if cli::same_file(&p.path, &out) {
            self.error = Some("Choose another file: the source ROM is never overwritten.".into());
            return;
        }
        let level = &doc.now.level;
        let done = if picture {
            let rgb = level.draw(&p.rom, &p.skins[&(level.theme, level.background)].theme, true).concat();
            image::save_buffer_with_format(&out, &rgb, 1024, 1024, image::ColorType::Rgb8, image::ImageFormat::Png).map_err(|e| e.to_string())
        } else {
            std::fs::write(&out, &level.map).map_err(|e| e.to_string())
        };
        match done {
            Ok(()) => self.status = format!("{} written", out.file_name().unwrap_or_default().to_string_lossy()),
            Err(e) => self.error = Some(e),
        }
    }

    // ---- long computations

    fn start_job(&mut self, text: &str, ctx: &egui::Context, work: impl FnOnce() -> Result<Done, String> + Send + 'static) {
        let Some(level) = self.doc().map(|d| d.now.level.clone()) else { return };
        let (tx, result) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
        self.job = Some(Job { id: self.current, level, result });
        self.status = text.into();
    }
    fn start_coast(&mut self, ctx: &egui::Context) {
        let Some(p) = &self.project else { return };
        let level = &p.docs[&self.current].now.level;
        let (rom, map, t) = (p.rom.clone(), level.map.clone(), level.theme);
        if t == BEACH {
            self.start_job("Drawing the coast...", ctx, move || coast::solve(&rom, &theme::load(&rom, t, t)?, &map).map(Done::Coast));
        } else {
            self.start_job("Drawing the borders...", ctx, move || {
                let th = theme::load(&rom, t, t)?;
                Ok(Done::Borders(Lessons::load(&rom, t, &th)?.finish(&map, &th)))
            });
        }
    }
    fn poll_job(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.job else { return };
        let result = match job.result.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("This could not be computed.".into()),
        };
        let Some(Job { id, level: before, .. }) = self.job.take() else { return };
        self.status.clear();
        self.toast = None;
        let done = match result {
            Ok(Done::Models(list)) => return self.models_done(list, ctx),
            Ok(Done::Arenas(list)) => return self.arenas_done(list, ctx),
            Ok(d) => d,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let Some(doc) = self.project.as_mut().and_then(|p| p.docs.get_mut(&id)) else { return };
        if doc.now.level != before {
            self.status = "The track changed in the meantime: the drawing was not applied.".into();
            return;
        }
        let by_hand = |failed: &[(i32, i32)], help: &str| {
            let list: Vec<String> = failed.iter().take(8).map(|(x, y)| format!("({x}, {y})")).collect();
            (!list.is_empty()).then(|| format!("No natural border was found around these tiles: {}. {help}", list.join(", ")))
        };
        match done {
            Done::Coast(c) => {
                if c.changed > 0 {
                    doc.edit(|a| a.level.map = c.map);
                }
                self.status = match (c.changed, c.smoothed) {
                    (0, _) => "The coast needs no change.".into(),
                    (n, false) => format!("Coast drawn: {n} tiles changed."),
                    (n, true) => format!("Coast drawn: {n} tiles changed, the narrow parts were rounded."),
                };
                if let Some((x, y)) = c.failed {
                    self.error = Some(format!("No natural coast was found around tile ({x}, {y}): widen the sand or the water there, or finish it by hand."));
                }
            }
            Done::Borders(b) => {
                if b.changed > 0 {
                    doc.edit(|a| a.level.map = b.map);
                }
                self.status = if b.changed == 0 { "The borders need no change.".into() } else { format!("Borders drawn: {} tiles changed.", b.changed) };
                self.error = by_hand(&b.failed, "Give more room to each ground there, or finish them by hand.");
            }
            Done::Road(level, failed) => {
                doc.edit(|a| a.level = *level);
                self.picked = None;
                self.status = "Track drawn. Press F5 to drive on it.".into();
                self.error = by_hand(&failed, "Move the road a little and draw it again, or finish them by hand.");
            }
            Done::Models(_) | Done::Arenas(_) => {}
        }
    }

    // ---- interface

    fn shortcuts(&mut self, ctx: &egui::Context) {
        // Before the field loses the keyboard, which keeps the name
        if self.renaming.is_some() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.renaming = None;
        }
        if ctx.wants_keyboard_input() || self.ask.is_some() || self.error.is_some() {
            return;
        }
        let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(Modifiers::COMMAND, Key::O) {
            self.ask_open(None, ctx);
        }
        if self.project.is_none() {
            return;
        }
        if hit(Modifiers::COMMAND, Key::S) {
            self.export(false);
        }
        let redo = hit(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || hit(Modifiers::COMMAND, Key::Y);
        let undo = hit(Modifiers::COMMAND, Key::Z);
        if (redo || undo) && self.drag == Drag::None {
            self.step(redo);
        }
        if hit(Modifiers::SHIFT, Key::F5) {
            self.start_test(false, ctx);
        } else if hit(Modifiers::NONE, Key::F5) {
            self.start_test(true, ctx);
        }
        if self.tab == Tab::Backgrounds {
            return;
        }
        if hit(Modifiers::NONE, Key::F2) {
            self.start_rename();
        }
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            self.copy_selection();
        }
        if ctx.input(|i| i.modifiers.any()) {
            return;
        }
        for (t, _, key, _, _) in Tool::ALL {
            if hit(Modifiers::NONE, key) && self.can_use(t) {
                self.set_tool(t);
            }
        }
        if hit(Modifiers::NONE, Key::H) {
            self.fit = true;
        }
        if hit(Modifiers::NONE, Key::Escape) {
            self.selection = None;
            self.picked = None;
        }
        let turn = hit(Modifiers::NONE, Key::E) as i32 - hit(Modifiers::NONE, Key::Q) as i32;
        let delete = hit(Modifiers::NONE, Key::Delete);
        if let Some(n) = self.picked
            && (turn != 0 || delete)
        {
            let (tool, set) = (self.tool, self.gate_set);
            if tool == Tool::Gates && turn != 0 {
                self.edit(|a| {
                    if let Some(g) = a.gates[set].get_mut(n) {
                        g.angle = from_degrees(((degrees(g.angle) / 15.0).round() + turn as f32) * 15.0);
                    }
                });
            }
            if delete {
                self.delete_picked(n);
            }
        }
    }

    fn set_tool(&mut self, t: Tool) {
        if self.tool != t {
            self.tool = t;
            self.picked = None;
            if matches!(t, Tool::Items | Tool::Objects) {
                self.show_items = true;
            }
        }
    }
    fn edit(&mut self, f: impl FnOnce(&mut Arena)) {
        if let Some(d) = self.doc() {
            d.edit(f);
        }
    }
    fn delete_picked(&mut self, n: usize) {
        let (tool, set) = (self.tool, self.gate_set);
        self.edit(|a| match tool {
            Tool::Gates if n < a.gates[set].len() => drop(a.gates[set].remove(n)),
            Tool::Zones if n < a.zones.len() => drop(a.zones.remove(n)),
            Tool::Path if n < a.level.route.areas.len() => drop(a.level.route.areas.remove(n)),
            _ => {}
        });
        self.picked = None;
    }
    fn copy_selection(&mut self) {
        if let (Some((a, b)), Some(d)) = (self.selection, self.doc()) {
            self.stamp = d.copy(a, b);
            self.selection = None;
            self.tool = Tool::Pencil;
        }
    }

    fn top_bar(&mut self, ctx: &egui::Context) {
        let frame = Frame::new().fill(PANEL).inner_margin(Margin::symmetric(14, 9));
        egui::TopBottomPanel::top("top").frame(frame).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(32.0);
                let name = ui.painter().layout_no_wrap("SMK Editor".into(), look::title_font(20.0), Color32::WHITE);
                let (r, b) = ui.allocate_exact_size(vec2(38.0 + name.size().x, 30.0), Sense::click());
                look::logo(ui.painter(), r.min, 30.0);
                ui.painter().galley(pos2(r.left() + 38.0, r.center().y - name.size().y / 2.0), name, TEXT);
                b.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "About SMK Editor"));
                if b.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("About SMK Editor").clicked() {
                    self.ask = Some(Ask::About);
                }
                self.file_menu(ui, ctx);
                if self.project.is_none() {
                    return;
                }
                Frame::new().fill(look::BG).corner_radius(10).inner_margin(3).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (tab, sign, name) in [(Tab::Tracks, icon::MAP_TRIFOLD, "Tracks"), (Tab::Backgrounds, icon::MOUNTAINS, "Backgrounds")] {
                        let on = self.tab == tab;
                        let text = RichText::new(format!("{sign}  {name}")).size(13.5).color(if on { ON_ACCENT } else { TEXT });
                        let b = egui::Button::new(text).fill(if on { ACCENT } else { Color32::TRANSPARENT }).min_size(vec2(0.0, 26.0));
                        if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && self.drag == Drag::None {
                            self.tab = tab;
                        }
                    }
                });
                let state = |can: Option<(bool, bool)>| can.unwrap_or_default();
                let (u, r) = match self.tab {
                    Tab::Tracks => state(self.doc().map(|d| (d.can_undo(), d.can_redo()))),
                    Tab::Backgrounds => state(self.sky().map(|d| (d.can_undo(), d.can_redo()))),
                };
                let b = look::icon_button(ui, icon::ARROW_U_UP_LEFT, "Undo", false, u, 32.0);
                if look::tip(b, "Undo", "Ctrl+Z", "").clicked() {
                    self.step(false);
                }
                let b = look::icon_button(ui, icon::ARROW_U_UP_RIGHT, "Redo", false, r, 32.0);
                if look::tip(b, "Redo", "Ctrl+Y", "").clicked() {
                    self.step(true);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let b = ui.add(look::primary(icon::EXPORT, "Export ROM").min_size(vec2(0.0, 32.0)));
                    if look::tip(b, "Export a new ROM", "Ctrl+S", "The ROM you opened is never overwritten.").clicked() {
                        self.export(false);
                    }
                    let title = self.project.as_ref().map_or(String::new(), |p| p.title(self.current));
                    let race = self.project.as_ref().is_some_and(|p| p.is_race(self.current));
                    if race {
                        ui.spacing_mut().button_padding.x = 8.0;
                        let caret = egui::Button::new(RichText::new(icon::CARET_DOWN).color(ON_ACCENT)).fill(GOOD).corner_radius(9).min_size(vec2(0.0, 32.0));
                        egui::containers::menu::MenuButton::from_button(caret).ui(ui, |ui| {
                            for (prix, sign, name, key) in [(true, icon::USERS_THREE, "Grand Prix, with the computer karts", "F5"), (false, icon::TIMER, "Time trial, alone and without items", "Shift+F5")] {
                                if ui.add(egui::Button::new(format!("{sign}   {name}")).shortcut_text(key).min_size(vec2(290.0, 28.0))).clicked() {
                                    self.start_test(prix, ctx);
                                }
                            }
                        });
                    }
                    let test = RichText::new(format!("{}  Test", icon::PLAY)).font(look::bold(14.0)).color(ON_ACCENT);
                    let b = ui.add(egui::Button::new(test).fill(GOOD).corner_radius(9).min_size(vec2(0.0, 32.0)));
                    if look::tip(b, "Test the track", "F5", &format!("Play on {title} right now, with your changes. Nothing is saved.")).clicked() {
                        self.start_test(true, ctx);
                    }
                    let p = self.project.as_ref().unwrap();
                    if p.is_modified() {
                        ui.label(RichText::new(format!("{}  Not exported", icon::CIRCLE_HALF)).size(12.5).color(ACCENT));
                    }
                    // Name of the track, in the room left
                    let theme = theme::name(p.docs[&self.current].now.level.theme);
                    let room = ui.available_rect_before_wrap();
                    let line = |text: String, font: FontId, color: Color32| {
                        let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
                        job.wrap = egui::text::TextWrapping::truncate_at_width((room.width() - 24.0).max(0.0));
                        ui.painter().layout_job(job)
                    };
                    let name = line(title, look::title_font(18.0), Color32::WHITE);
                    let sub = line(format!("{}  ·  {theme}", p.page_of(self.current).unwrap_or_default()), FontId::proportional(11.5), MUTED);
                    ui.painter().galley(pos2(room.left() + 12.0, room.center().y - 19.0), name, TEXT);
                    ui.painter().galley(pos2(room.left() + 12.0, room.center().y + 3.0), sub, TEXT);
                });
            });
        });
    }

    fn file_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let open = self.project.is_some();
        let item = |ui: &mut egui::Ui, on: bool, icon: &str, text: &str, key: &str| {
            ui.add_enabled(on, egui::Button::new(format!("{icon}   {text}")).shortcut_text(key).min_size(vec2(230.0, 28.0))).clicked()
        };
        ui.menu_button(format!("{}  File", icon::LIST), |ui| {
            if item(ui, true, icon::FOLDER_OPEN, "Open ROM...", "Ctrl+O") {
                self.ask_open(None, ctx);
            }
            if !self.recent.is_empty() {
                ui.menu_button(format!("{}   Open again", icon::CLOCK_COUNTER_CLOCKWISE), |ui| {
                    for path in self.recent.clone() {
                        if ui.button(path.file_name().unwrap_or_default().to_string_lossy()).on_hover_text(path.display().to_string()).clicked() {
                            self.ask_open(Some(path), ctx);
                        }
                    }
                });
            }
            ui.separator();
            if item(ui, open, icon::EXPORT, "Export a new ROM...", "Ctrl+S") {
                self.export(false);
            }
            if item(ui, open, icon::BANDAIDS, "Export an IPS patch...", "") {
                self.export(true);
            }
            ui.separator();
            if item(ui, open, icon::DOWNLOAD_SIMPLE, "Import a map (.mkt)...", "") {
                self.import_map();
            }
            if item(ui, open, icon::MAP_TRIFOLD, "Save the map (.mkt)...", "") {
                self.save_view(false);
            }
            if item(ui, open, icon::IMAGE, "Save a picture (.png)...", "") {
                self.save_view(true);
            }
            ui.separator();
            if item(ui, true, icon::INFO, "About SMK Editor", "") {
                self.ask = Some(Ask::About);
            }
            if item(ui, true, icon::SIGN_OUT, "Quit", "") {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }

    fn step(&mut self, redo: bool) {
        if self.tab == Tab::Backgrounds {
            if let Some(s) = self.sky() {
                if redo { s.redo() } else { s.undo() }
            }
            return;
        }
        self.picked = None;
        if let Some(d) = self.doc() {
            if redo { d.redo() } else { d.undo() }
        }
    }

    fn track_panel(&mut self, ctx: &egui::Context) {
        let mut next = None;
        let mut deed = None;
        let current = self.current;
        let Some(p) = &mut self.project else { return };
        // Card that is dragged in the list
        let dragged = egui::DragAndDrop::payload::<Id>(ctx).map(|i| *i);
        let frame = Frame::new().fill(PANEL).inner_margin(Margin { left: 12, right: 12, top: 10, bottom: 0 });
        egui::SidePanel::left("tracks").exact_width(262.0).resizable(false).show_separator_line(false).frame(frame).show(ctx, |ui| {
            let search = egui::TextEdit::singleline(&mut self.search).hint_text(format!("{}  Search a track", icon::MAGNIFYING_GLASS));
            ui.add(search.desired_width(f32::INFINITY).margin(Margin::symmetric(10, 7)));
            let find = self.search.trim().to_lowercase();
            // A search goes through the races and the arenas.
            if find.is_empty() {
                Frame::new().fill(look::BG).corner_radius(10).inner_margin(3).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.horizontal(|ui| {
                        let width = (ui.available_width() - 2.0) / 2.0;
                        for (battle, sign, name) in [(false, icon::FLAG_CHECKERED, "Races"), (true, icon::SWORD, "Battle")] {
                            let on = self.battles == battle;
                            let text = RichText::new(format!("{sign}  {name}")).size(13.5).color(if on { ON_ACCENT } else { TEXT });
                            let b = egui::Button::new(text).fill(if on { ACCENT } else { Color32::TRANSPARENT }).min_size(vec2(width, 28.0));
                            if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                self.battles = battle;
                            }
                        }
                    });
                });
            }
            let (what, help, ask) = if self.battles {
                ("Add an arena", "One more arena in the battle menu, on a page after those of the game. The others stay as they are.", Ask::AddArena)
            } else {
                ("Add a track", "One more race track, in a cup after those of the game. The others stay as they are.", Ask::AddTrack)
            };
            let ready = self.job.is_none();
            if find.is_empty() {
                egui::TopBottomPanel::bottom("add").show_separator_line(false).frame(Frame::new().inner_margin(Margin::symmetric(0, 10))).show_inside(ui, |ui| {
                    let b = look::wide(ui, ready, look::primary(icon::PLUS, what));
                    if look::tip(b, what, "", help).clicked() {
                        p.wanted = None;
                        self.ask = Some(ask.clone());
                    }
                });
            }
            egui::ScrollArea::vertical().id_salt((self.battles, find.is_empty())).auto_shrink(false).show(ui, |ui| {
                let mut sections = p.sections(self.battles);
                if !find.is_empty() {
                    // One section for each page that has something
                    let all = [p.sections(false), p.sections(true)].into_iter().flatten().flat_map(|s| s.pages);
                    sections = all.filter_map(|mut page| {
                        page.cards.retain(|c| c.track.as_ref().is_some_and(|(_, name)| format!("{} {name}", page.full).to_lowercase().contains(&find)));
                        (!page.cards.is_empty()).then(|| Section { title: page.full.clone(), pages: vec![page] })
                    }).collect();
                }
                if sections.is_empty() {
                    ui.label(RichText::new("No track with this name.").color(MUTED));
                }
                let reveal = self.reveal && find.is_empty();
                let mut cards = |ui: &mut egui::Ui, page: &Page| {
                    for pair in page.cards.chunks(2) {
                        ui.horizontal(|ui| {
                            for card in pair {
                                let slot = card.slot.filter(|_| find.is_empty());
                                let r = if let Some((id, name)) = &card.track {
                                    let r = track_card(ui, p, *id, name, current, slot.is_some(), &mut self.renaming);
                                    if reveal && *id == current {
                                        ui.scroll_to_rect(r.rect.expand(10.0), None);
                                        self.reveal = false;
                                    }
                                    if r.clicked() {
                                        next = Some(*id);
                                    }
                                    if slot.is_some() {
                                        r.dnd_set_drag_payload(*id);
                                    }
                                    if card.slot.is_some() || *id == Id::Arena {
                                        r.context_menu(|ui| card_menu(ui, p, *id, &mut deed, &mut self.ask));
                                    }
                                    r
                                } else {
                                    let r = free_card(ui, ready);
                                    if r.clicked() {
                                        p.wanted = card.slot;
                                        self.ask = Some(ask.clone());
                                    }
                                    r
                                };
                                if let (Some(slot), Some(id)) = (slot, dragged)
                                    && card.id() != Some(id)
                                    && r.contains_pointer()
                                {
                                    let fits = p.menu_of(id).can_move(id, slot);
                                    ui.painter().rect_stroke(r.rect, 11.0, Stroke::new(3.0, if fits { ACCENT } else { BAD }), StrokeKind::Inside);
                                    ui.ctx().set_cursor_icon(if fits { egui::CursorIcon::Grabbing } else { egui::CursorIcon::NotAllowed });
                                    if r.dnd_release_payload::<Id>().is_some() {
                                        deed = Some(Deed::Move(id, slot));
                                    }
                                }
                            }
                        });
                    }
                };
                // On the title of a page: at its first free place
                let mut dropped = None;
                let mut drop_on = |r: &egui::Response, page: &Page| {
                    if let Some(id) = r.dnd_release_payload::<Id>()
                        && let Some(slot) = page.cards.iter().filter(|c| c.track.is_none()).find_map(|c| c.slot)
                    {
                        dropped = Some(Deed::Move(*id, slot));
                    }
                };
                for (i, s) in sections.iter().enumerate() {
                    if !find.is_empty() {
                        fold_line(ui, &s.title, true, false, s.pages[0].additions(), s.pages[0].count());
                        cards(ui, &s.pages[0]);
                        continue;
                    }
                    let added = s.pages.iter().map(Page::additions).sum();
                    let count = s.pages.iter().map(Page::count).sum();
                    let holds = s.pages.iter().any(|p| p.has(current));
                    let r = fold(ui, (self.battles, &s.title), &s.title, false, added, count, i == 0 || added > 0, reveal && holds, |ui| {
                        if let [page] = &s.pages[..] {
                            cards(ui, page);
                            return;
                        }
                        for page in &s.pages {
                            let open = page.title != "Mirror";
                            let r = fold(ui, &page.full, &page.title, true, page.additions(), page.count(), open && page.count() > 0, reveal && page.has(current), |ui| cards(ui, page));
                            drop_on(&r, page);
                        }
                    });
                    if let [page] = &s.pages[..] {
                        drop_on(&r, page);
                    }
                }
                deed = deed.take().or(dropped);
                if let (Some(_), Some(at)) = (dragged, ui.ctx().pointer_latest_pos()) {
                    let list = ui.clip_rect();
                    let push = (list.top() + 50.0 - at.y).max(0.0) - (at.y - list.bottom() + 50.0).max(0.0);
                    if push != 0.0 && list.x_range().contains(at.x) {
                        ui.scroll_with_delta_animation(vec2(0.0, push.clamp(-50.0, 50.0) * 0.3), egui::style::ScrollAnimation::none());
                    }
                    ui.ctx().request_repaint();
                }
                ui.add_space(12.0);
            });
        });
        if let (Some(id), Some(at)) = (dragged, ctx.pointer_latest_pos()) {
            let g = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("dragged")));
            let rect = Rect::from_center_size(at + vec2(26.0, 30.0), Vec2::splat(76.0));
            g.rect_filled(rect.expand(4.0), 9.0, ACCENT);
            if let Some(t) = p.thumbnail(id, ctx) {
                g.image(t, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
        }
        match deed {
            Some(Deed::Move(id, slot)) => self.do_move(id, slot),
            Some(Deed::TakeOut(id)) => self.take_out(id),
            Some(Deed::Rename(id)) => {
                self.go(id, ctx);
                self.start_rename();
            }
            None => {}
        }
        if let Some(id) = next {
            self.go(id, ctx);
        }
    }

    fn side_panel(&mut self, ctx: &egui::Context) {
        let frame = Frame::new().fill(PANEL).inner_margin(Margin { left: 12, right: 12, top: 10, bottom: 0 });
        egui::SidePanel::right("tools").exact_width(336.0).resizable(false).show_separator_line(false).frame(frame).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                let battle = self.project.as_ref().is_some_and(|p| !p.is_race(self.current));
                match self.tool {
                    Tool::Path if battle => look::card(ui, icon::LIFEBUOY, "Rescues", |ui| self.path_options(ui)),
                    Tool::Starts if battle => look::card(ui, icon::FLAG_CHECKERED, "Starts", |ui| self.start_options(ui)),
                    Tool::Objects => look::card(ui, icon::SHAPES, "Objects", |ui| self.object_options(ui)),
                    Tool::Road => look::card(ui, icon::ROAD_HORIZON, "Road", |ui| self.road_options(ui, ctx)),
                    Tool::Path => look::card(ui, icon::PATH, "Computer karts", |ui| self.path_options(ui)),
                    Tool::Starts => look::card(ui, icon::FLAG_CHECKERED, "Starts and finish line", |ui| self.start_options(ui)),
                    Tool::Items => look::card(ui, icon::QUESTION, "Items", |ui| self.item_options(ui)),
                    Tool::Gates => look::card(ui, icon::FLAG_PENNANT, "Gate Rush gates", |ui| self.gate_options(ui)),
                    Tool::Zones => look::card(ui, icon::LIFEBUOY, "Rescue zones", |ui| self.zone_options(ui)),
                    _ => look::card(ui, icon::PAINT_BRUSH, "Brush", |ui| self.brush_options(ui, ctx)),
                }
                if !matches!(self.tool, Tool::Road | Tool::Path | Tool::Starts | Tool::Gates | Tool::Zones) {
                    look::card(ui, icon::FLIP_HORIZONTAL, "Symmetry", |ui| self.symmetry_options(ui));
                }
                if self.current == Id::Arena {
                    look::card(ui, icon::ISLAND, "Arena", |ui| self.arena_options(ui));
                }
                if matches!(self.current, Id::Added(_)) {
                    let race = self.project.as_ref().is_some_and(|p| p.is_race(self.current));
                    let (sign, title) = if race { (icon::FLAG_BANNER, "Track") } else { (icon::ISLAND, "Arena") };
                    look::card(ui, sign, title, |ui| self.extra_options(ui));
                }
                let placed = self.project.as_ref().is_some_and(|p| p.can_be_placed(self.current));
                if placed {
                    look::card(ui, icon::LIST_NUMBERS, "Menu", |ui| self.place_options(ui));
                }
                look::card(ui, icon::MOUNTAINS, "Background", |ui| self.background_options(ui));
                self.issue_list(ui);
                ui.add_space(12.0);
            });
        });
    }

    fn symmetry_options(&mut self, ui: &mut egui::Ui) {
        let icons = [icon::SQUARE, icon::SQUARE_SPLIT_HORIZONTAL, icon::SQUARE_SPLIT_VERTICAL, icon::GRID_FOUR, icon::ARROWS_CLOCKWISE];
        ui.horizontal(|ui| {
            for ((s, name), i) in Symmetry::ALL.into_iter().zip(icons) {
                let b = look::icon_button(ui, i, name, self.symmetry == s, true, 38.0);
                if look::tip(b, name, "", "Applies to the tiles, and to the new objects and items.").clicked() {
                    self.symmetry = s;
                }
            }
        });
    }

    fn brush_options(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(p) = &self.project else { return };
        let level = &p.docs[&self.current].now.level;
        let t = level.theme;
        let skin = &p.skins[&(t, level.background)];
        if self.tool == Tool::Select {
            if self.selection.is_none() {
                ui.label(RichText::new("Drag on the map to select an area.").color(MUTED));
            } else if look::wide(ui, true, look::primary(icon::COPY, "Copy as a brush")).clicked() {
                self.copy_selection();
            }
            return;
        }
        // Preview of the brush
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
            ui.painter().rect_filled(rect, 8.0, look::BG);
            let (w, h) = (self.stamp.w, self.stamp.h);
            let s = (40.0 / w.max(h) as f32).min(32.0);
            let o = rect.center() - vec2(w as f32, h as f32) * s / 2.0;
            for (i, &t) in self.stamp.tiles.iter().enumerate() {
                let r = Rect::from_min_size(o + vec2((i % w) as f32, (i / w) as f32) * s, Vec2::splat(s));
                ui.painter().image(skin.sheet.id(), r, tile_uv(t), Color32::WHITE);
            }
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                if (w, h) == (1, 1) {
                    let n = self.stamp.tiles[0];
                    let name = theme::surface_name(skin.theme.surface[n as usize]);
                    ui.label(RichText::new(capital(name)).font(look::bold(14.0)).color(Color32::WHITE));
                    ui.label(RichText::new(format!("Tile {n:02X}")).size(12.0).color(MUTED));
                } else {
                    ui.label(RichText::new("Block of tiles").font(look::bold(14.0)).color(Color32::WHITE));
                    ui.label(RichText::new(format!("{w} x {h}")).size(12.0).color(MUTED));
                }
            });
        });
        if (self.stamp.w, self.stamp.h) == (1, 1) {
            ui.horizontal(|ui| {
                ui.label("Size");
                ui.add(egui::Slider::new(&mut self.size, 1..=24));
            });
        }
        // Palette: rows without any tile are left out.
        let rows: Vec<usize> = (0..16).filter(|r| (r * 16..r * 16 + 16).any(|n| skin.theme.used[n])).collect();
        let cell = 18.0;
        let (rect, response) = ui.allocate_exact_size(vec2(288.0, cell * rows.len() as f32), Sense::click_and_drag());
        let place = |n: usize| {
            let row = rows.iter().position(|&r| r == n / 16)?;
            Some(Rect::from_min_size(rect.min + vec2((n % 16) as f32, row as f32) * cell, Vec2::splat(cell)))
        };
        ui.painter().rect_filled(rect.expand(2.0), 5.0, look::BG);
        for n in (0..256).filter(|&n| skin.theme.used[n]) {
            if let Some(r) = place(n) {
                ui.painter().image(skin.sheet.id(), r, tile_uv(n as u8), Color32::WHITE);
            }
        }
        let at = |p: Pos2| {
            let v = (p - rect.min) / cell;
            ((v.x as i32).clamp(0, 15), rows[(v.y.max(0.0) as usize).min(rows.len() - 1)] as i32)
        };
        let pressed = response.contains_pointer() && ui.input(|i| i.pointer.primary_pressed());
        if let Some(pos) = response.interact_pointer_pos().or(response.hover_pos()) {
            let c = at(pos);
            if pressed {
                self.palette_from = Some(c);
            }
            if let Some(from) = self.palette_from {
                let (x0, y0, x1, y1) = span(from, c);
                let tiles: Vec<u8> = (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (y * 16 + x) as u8)).collect();
                // A tile that does not exist cannot be painted.
                if tiles.iter().all(|&t| skin.theme.used[t as usize]) {
                    self.stamp = Stamp { w: (x1 - x0 + 1) as usize, h: (y1 - y0 + 1) as usize, tiles };
                }
            }
            let n = (c.1 * 16 + c.0) as usize;
            if let Some(r) = place(n).filter(|_| skin.theme.used[n]) {
                ui.painter().rect_stroke(r, 2.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Outside);
                response.on_hover_text(format!("{}, tile {n:02X}", capital(theme::surface_name(skin.theme.surface[n]))));
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.palette_from = None;
        }
        let one = self.stamp.tiles[0] as usize;
        if self.stamp.tiles.iter().enumerate().all(|(i, &t)| t as usize == one + i / self.stamp.w * 16 + i % self.stamp.w)
            && let Some(first) = place(one)
        {
            let r = Rect::from_min_size(first.min, vec2(self.stamp.w as f32, self.stamp.h as f32) * cell);
            ui.painter().rect_stroke(r, 2.0, Stroke::new(4.0, Color32::BLACK), StrokeKind::Outside);
            ui.painter().rect_stroke(r, 2.0, Stroke::new(2.5, ACCENT), StrokeKind::Outside);
        }
        if t == BEACH {
            let mean = skin.mean.clone();
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (name, tile) in [("Sand", 0x17), ("Shallow", 0x07), ("Deep water", 0x00)] {
                    // Deep and shallow water look the same in the game: a darker square tells them apart.
                    let color = if tile == 0 { Color32::from_rgb(38, 58, 190) } else { mean[tile as usize] };
                    if look::swatch_button(ui, self.stamp == Stamp::one(tile), name, color).clicked() {
                        self.stamp = Stamp::one(tile);
                    }
                }
            });
            let b = look::wide(ui, self.job.is_none(), look::primary(icon::MAGIC_WAND, "Draw a natural coast"));
            let help = "Paint the island with plain sand and shallow water, then click: the shore line is chosen for you. Blocks, bushes and closed pools are kept.";
            if look::tip(b, "Draw a natural coast", "", help).clicked() {
                self.start_coast(ctx);
            }
        } else {
            let b = look::wide(ui, self.job.is_none(), look::primary(icon::MAGIC_WAND, "Draw natural borders"));
            let help = "Paint road, grass, sand, lava... with plain tiles, then click: the tiles between them are chosen as the game does. What is already right does not change.";
            if look::tip(b, "Draw natural borders", "", help).clicked() {
                self.start_coast(ctx);
            }
        }
    }

    fn item_options(&mut self, ui: &mut egui::Ui) {
        let Some(p) = &self.project else { return };
        let level = &p.docs[&self.current].now.level;
        let skin = &p.skins[&(level.theme, level.background)];
        gauge(ui, level.items.len(), level::MAX_ITEMS);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for &code in &p.codes {
                let (w, h, tiles) = p.rom.pattern(code);
                let (rect, r) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::click());
                let s = (38.0 / w.max(h) as f32).min(17.0);
                ui.painter().rect(rect, 9.0, if r.hovered() { Color32::from_rgb(74, 84, 122) } else { RAISED }, outline(code == self.code), StrokeKind::Inside);
                let o = rect.center() - vec2(w as f32, h as f32) * s / 2.0;
                for (i, &t) in tiles.iter().enumerate().filter(|t| *t.1 != 0xff) {
                    let r = Rect::from_min_size(o + vec2((i % w) as f32, (i / w) as f32) * s, Vec2::splat(s));
                    ui.painter().image(skin.sheet.id(), r, tile_uv(t), Color32::WHITE);
                }
                if r.on_hover_text(format!("{w} x {h} tiles")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.code = code;
                }
            }
        });
        ui.label(RichText::new("Click on the map to add, drag to move, right click to delete.").size(12.0).color(MUTED));
    }

    fn gate_options(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (k, name) in ["Set A", "Set B"].into_iter().enumerate() {
                if ui.add_sized([140.0, 30.0], egui::Button::selectable(self.gate_set == k, name).fill(if self.gate_set == k { ACCENT } else { RAISED })).clicked() {
                    self.gate_set = k;
                    self.picked = None;
                }
            }
        });
        let (set, picked, most) = (self.gate_set, self.picked, self.gates_max());
        self.gates_button(ui);
        let Some(doc) = self.doc() else { return };
        gauge(ui, doc.now.gates[set].len(), most);
        let Some(g) = picked.and_then(|n| doc.now.gates[set].get(n).copied()) else {
            ui.label(RichText::new("At least 8 gates per set. The game picks a set, then its gates at random.\n\nClick on the map to add a gate, drag to move it, right click to delete it.").size(12.0).color(MUTED));
            return;
        };
        let n = picked.unwrap();
        let mut d = degrees(g.angle).round();
        ui.label(RichText::new(format!("Gate {}", n + 1)).font(look::bold(14.0)).color(Color32::WHITE));
        let r = ui.horizontal(|ui| {
            ui.label("Angle");
            ui.add(egui::Slider::new(&mut d, 0.0..=359.0).step_by(5.0).suffix("°"))
        });
        let r = look::tip(r.inner, "Angle", "Q / E", "");
        if r.drag_started() {
            doc.begin();
        }
        if r.changed() {
            doc.edit(|a| a.gates[set][n].angle = from_degrees(d));
        }
        if r.drag_stopped() {
            doc.end();
        }
        if ui.button(format!("{}  Delete the gate", icon::TRASH)).clicked() {
            self.delete_picked(n);
        }
    }

    fn zone_options(&mut self, ui: &mut egui::Ui) {
        let Some(p) = &mut self.project else { return };
        let doc = p.docs.get_mut(&self.current).unwrap();
        ui.label(RichText::new("A kart that falls in deep water is dropped at the point of the first zone that contains it.\n\nDrag on the map to add a zone, drag a dot to move a drop point.").size(12.0).color(MUTED));
        let (mut swap, mut delete) = (None, None);
        ui.spacing_mut().item_spacing.y = 4.0;
        for (i, z) in doc.now.zones.iter().enumerate() {
            let on = self.picked == Some(i);
            let fill = if on { RAISED } else { look::BG };
            Frame::new().fill(fill).stroke(outline(on)).corner_radius(8).inner_margin(Margin::symmetric(8, 3)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let text = RichText::new(format!("Zone {}", i + 1)).color(if on { ACCENT } else { TEXT });
                    if ui.add(egui::Label::new(text).sense(Sense::click()).selectable(false)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.picked = Some(i);
                    }
                    ui.label(RichText::new(format!("{} {}, {}", icon::ARROW_RIGHT, z.drop.0, z.drop.1)).size(12.0).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if look::icon_button(ui, icon::TRASH, "Delete the zone", false, true, 26.0).on_hover_text("Delete the zone").clicked() {
                            delete = Some(i);
                        }
                        if look::icon_button(ui, icon::ARROW_UP, "Move the zone up", false, i > 0, 26.0).on_hover_text("Check this zone earlier").clicked() {
                            swap = Some(i);
                        }
                    });
                });
            });
        }
        if let Some(i) = swap {
            doc.edit(|a| a.zones.swap(i, i - 1));
            self.picked = Some(i - 1);
        }
        if let Some(i) = delete {
            self.delete_picked(i);
        }
    }

    fn arena_options(&mut self, ui: &mut egui::Ui) {
        let Some(doc) = self.doc() else { return };
        ui.label(RichText::new("Name in the menu").size(12.0).color(MUTED));
        let mut name = doc.now.name.clone();
        let r = ui.add(egui::TextEdit::singleline(&mut name).char_limit(NAME_MAX).font(look::title_font(17.0)).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 7)));
        if r.gained_focus() {
            doc.begin();
        }
        if r.changed() {
            let name: String = name.to_uppercase().chars().filter(|c| matches!(c, 'A'..='Z' | '0'..='9' | ' ')).take(NAME_MAX).collect();
            doc.edit(|a| a.name = name);
        }
        if r.lost_focus() {
            doc.end();
        }
        ui.label(RichText::new("Last place of the first page of the battle menu.\n\nP1 and P2 are the starts, those of Battle Map 2: move them there. S is the centre.").size(12.0).color(MUTED));
        if ui.button(format!("{}  Delete this arena", icon::TRASH)).clicked() {
            self.ask = Some(Ask::RemoveArena);
        }
    }

    fn issue_list(&mut self, ui: &mut egui::Ui) {
        if self.issues.is_empty() {
            let frame = Frame::new().fill(GOOD.gamma_multiply(0.12)).corner_radius(12).inner_margin(12);
            frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(format!("{}  No problem found", icon::CHECK_CIRCLE)).color(GOOD));
            });
            return;
        }
        let mut goto = None;
        look::card(ui, icon::WARNING, "To check", |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            for i in &self.issues {
                let (color, sign) = if i.severity == Severity::Error { (BAD, icon::X_CIRCLE) } else { (WARN, icon::WARNING) };
                let text = RichText::new(format!("{sign}  {}", i.text)).size(13.0).color(color);
                let r = Frame::new().fill(color.gamma_multiply(0.12)).corner_radius(8).inner_margin(8).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(text).wrap().selectable(false));
                });
                if i.at.is_some() {
                    let r = r.response.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.on_hover_text("Click to see it").clicked() {
                        goto = i.at;
                    }
                }
            }
        });
        if let Some((x, y)) = goto {
            self.zoom = self.zoom.max(16.0);
            self.selection = Some(((x, y), (x, y)));
            // Centred by the next frame, which knows the size of the view.
            self.origin = vec2(f32::NAN, 0.0);
        }
    }

    /// Bars laid over the map: tools, view, messages.
    fn overlays(&mut self, ctx: &egui::Context, view: Rect) {
        let area = |name: &str| egui::Area::new(egui::Id::new(name)).order(egui::Order::Middle).constrain_to(view);
        area("tool bar").fixed_pos(view.left_top() + vec2(12.0, 12.0)).show(ctx, |ui| {
            look::floating().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (i, (t, name, key, help, sign)) in Tool::ALL.into_iter().enumerate() {
                        if !self.can_use(t) {
                            continue;
                        }
                        if i == 4 || i == 6 {
                            let (r, _) = ui.allocate_exact_size(vec2(40.0, 5.0), Sense::hover());
                            ui.painter().hline(r.shrink2(vec2(7.0, 0.0)).x_range(), r.center().y, Stroke::new(1.0, LINE));
                        }
                        let b = look::icon_button(ui, sign, name, self.tool == t, true, 40.0);
                        if look::tip(b, name, key.name(), help).clicked() {
                            self.set_tool(t);
                        }
                    }
                });
            });
        });
        area("view bar").pivot(Align2::RIGHT_BOTTOM).fixed_pos(view.right_bottom() - vec2(12.0, 12.0)).show(ctx, |ui| {
            look::floating().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (on, sign, name, help) in [
                        (&mut self.show_items, icon::QUESTION, "Show the items", ""),
                        (&mut self.show_surfaces, icon::STACK, "Show the surfaces", "Red: wall. Purple: fall. Light blue: shallow water. Green: road. Orange: off-road."),
                        (&mut self.show_grid, icon::GRID_NINE, "Show the grid", ""),
                        (&mut self.show_starts, icon::FLAG_CHECKERED, "Show the starts", "Race: the 8 karts, from the first to the last, all facing up. In time trial, the kart starts just ahead of number 1. Battle: P1 faces up, P2 faces down. Move them with the Starts tool."),
                        (&mut self.show_outside, icon::WAVES, "Show the surroundings", "Beyond the map, the game repeats the first tile of the theme: water for Koopa Beach, grass for Donut Plains. It goes with the theme and cannot be changed for one track."),
                    ] {
                        if look::tip(look::icon_button(ui, sign, name, *on, true, 32.0), name, "", help).clicked() {
                            *on = !*on;
                        }
                    }
                    ui.add_space(6.0);
                    let mut factor = 1.0;
                    if look::icon_button(ui, icon::MINUS, "Zoom out", false, true, 32.0).on_hover_text("Zoom out").clicked() {
                        factor = 0.8;
                    }
                    let (r, _) = ui.allocate_exact_size(vec2(44.0, 32.0), Sense::hover());
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("{:.0} %", self.zoom / 8.0 * 100.0), FontId::proportional(13.0), TEXT);
                    if look::icon_button(ui, icon::PLUS, "Zoom in", false, true, 32.0).on_hover_text("Zoom in").clicked() {
                        factor = 1.25;
                    }
                    if factor != 1.0 {
                        self.zoom_at(view.size() / 2.0, factor);
                    }
                    if look::tip(look::icon_button(ui, icon::CORNERS_OUT, "Whole map", false, true, 32.0), "Whole map", "H", "").clicked() {
                        self.fit = true;
                    }
                });
            });
        });
    }

    fn zoom_at(&mut self, c: Vec2, factor: f32) {
        let old = self.zoom;
        self.zoom = (old * factor).clamp(2.0, 64.0);
        self.origin = c - (c - self.origin) * (self.zoom / old);
    }

    /// The last message, for a few seconds.
    fn messages(&mut self, ctx: &egui::Context, view: Rect) {
        let now = ctx.input(|i| i.time);
        if !self.status.is_empty() {
            self.toast = Some((std::mem::take(&mut self.status), now));
        }
        let busy = self.job.is_some();
        let Some((text, since)) = &self.toast else { return };
        let age = now - since;
        if age > 4.5 && !busy {
            self.toast = None;
            return;
        }
        let fade = if busy { 1.0 } else { ((4.5 - age) / 0.4).min(1.0) as f32 };
        let place = pos2(view.center().x, view.top() + 14.0);
        let area = egui::Area::new(egui::Id::new("message")).order(egui::Order::Foreground).interactable(false);
        area.pivot(Align2::CENTER_TOP).fixed_pos(place).show(ctx, |ui| {
            ui.set_opacity(fade);
            look::floating().inner_margin(Margin::symmetric(16, 9)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if busy {
                        ui.add(egui::Spinner::new().size(16.0).color(ACCENT));
                    } else {
                        ui.label(RichText::new(icon::INFO).size(16.0).color(ACCENT));
                    }
                    ui.add(egui::Label::new(RichText::new(text).color(Color32::WHITE)).extend());
                });
            });
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(if age > 4.0 { 16 } else { 200 }));
    }

    fn welcome(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(Frame::new().fill(look::BG)).show(ctx, |ui| {
            let view = ui.max_rect();
            dots(ui.painter(), view);
            let band = |y: f32| Rect::from_min_size(pos2(view.left(), y), vec2(view.width(), 24.0));
            for y in [view.top(), view.bottom() - 24.0] {
                look::chequers(ui.painter(), band(y), 12.0, look::BG, Color32::from_rgb(33, 39, 60));
            }
            circuit(ui.painter(), view);
            let size = vec2(520.0, 376.0 + 24.0 * self.recent.len().min(3) as f32);
            let rect = Rect::from_center_size(view.center(), size);
            let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
            ui.painter().add(look::shadow().as_shape(rect, egui::CornerRadius::same(20)));
            let edge = if hovering { Stroke::new(2.5, ACCENT) } else { Stroke::new(1.0, LINE) };
            ui.painter().rect(rect, 20.0, PANEL, edge, StrokeKind::Inside);
            look::logo(ui.painter(), pos2(rect.center().x - 36.0, rect.top() + 34.0), 72.0);
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(30.0)), |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(88.0);
                    ui.label(RichText::new("SMK Editor").font(look::title_font(34.0)).color(Color32::WHITE));
                    ui.label(RichText::new("Draw your own tracks and battle arenas").size(15.0).color(MUTED));
                    ui.add_space(16.0);
                    let b = look::primary(icon::FOLDER_OPEN, "Open a ROM").min_size(vec2(220.0, 46.0));
                    if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.ask_open(None, ctx);
                    }
                    ui.label(RichText::new("or drop the file here").size(12.5).color(MUTED));
                    ui.add_space(8.0);
                    for path in self.recent.iter().take(3).cloned().collect::<Vec<_>>() {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        let text = RichText::new(format!("{}  {name}", icon::CLOCK_COUNTER_CLOCKWISE)).size(13.5);
                        if ui.add(egui::Button::new(text).frame(false).truncate()).on_hover_text(path.display().to_string()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.ask_open(Some(path), ctx);
                        }
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("Super Mario Kart and Super Mario Kart Deluxe, USA or Europe").size(12.5).color(MUTED));
                });
            });
        });
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        let Some(p) = &self.project else { return };
        let doc = &p.docs[&self.current];
        let key = (self.current, doc.revision, self.show_items, self.show_surfaces);
        if self.map_key == Some(key) {
            return;
        }
        let level = &doc.now.level;
        let th = &p.skins[&(level.theme, level.background)].theme;
        let mut px: Vec<Color32> = level.draw(&p.rom, th, self.show_items).into_iter().map(|c| Color32::from_rgb(c[0], c[1], c[2])).collect();
        if self.show_surfaces {
            for (i, c) in px.iter_mut().enumerate() {
                let t = level.map[i / 1024 / 8 * SIZE + i % 1024 / 8];
                *c = c.lerp_to_gamma(surface_color(th.surface[t as usize]), 0.45);
            }
        }
        let img = ColorImage::new([1024, 1024], px);
        match &mut self.map {
            Some(t) => t.set(img, TextureOptions::NEAREST),
            None => self.map = Some(ctx.load_texture("map", img, TextureOptions::NEAREST)),
        }
        if self.map_key.is_none_or(|k| (k.0, k.1) != (key.0, key.1)) {
            self.issues = p.check(self.current);
        }
        self.map_key = Some(key);
    }

    fn canvas(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(Frame::new().fill(look::BG)).show(ctx, |ui| {
            let (view, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
            if self.fit {
                // Room for the tools on the left and the view bar at the bottom
                let room = Rect::from_min_max(view.min + vec2(76.0, 16.0), view.max - vec2(16.0, 66.0));
                self.zoom = (room.width().min(room.height())).max(256.0) / SIZE as f32;
                self.origin = room.center() - view.min - Vec2::splat(self.zoom * SIZE as f32) / 2.0;
                self.fit = false;
            }
            if self.origin.x.is_nan() {
                let p = self.selection.map_or((64, 64), |s| s.0);
                self.origin = view.size() / 2.0 - vec2(p.0 as f32 + 0.5, p.1 as f32 + 0.5) * self.zoom;
            }
            let hover = ctx.input(|i| i.pointer.latest_pos()).filter(|_| response.contains_pointer());
            // Zoom around the pointer, pan with the middle button or Space
            if let Some(pos) = hover {
                let scroll = ctx.input(|i| i.smooth_scroll_delta.y) / 200.0 + ctx.input(|i| i.zoom_delta()).ln();
                if scroll != 0.0 {
                    self.zoom_at(pos - view.min, scroll.exp());
                }
            }
            let space = ctx.input(|i| i.key_down(Key::Space)) && !ctx.wants_keyboard_input();
            if response.dragged_by(egui::PointerButton::Middle) || (space && response.dragged_by(egui::PointerButton::Primary)) {
                self.origin += response.drag_delta();
            }
            if !space {
                self.mouse(ctx, view, hover);
            }
            self.refresh(ctx);
            self.paint(ui, view, hover);
            self.overlays(ctx, view);
            self.messages(ctx, view);
        });
    }

    /// Map position in tiles, fractional.
    fn tile_at(&self, view: Rect, p: Pos2) -> Vec2 {
        (p - view.min - self.origin) / self.zoom
    }

    fn mouse(&mut self, ctx: &egui::Context, view: Rect, hover: Option<Pos2>) {
        let (pressed, down, second, shift) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.secondary_pressed(), i.modifiers.shift));
        let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) else { return };
        let f = self.tile_at(view, pos);
        let t = (f.x.floor() as i32, f.y.floor() as i32);
        let inside = (0..SIZE as i32).contains(&t.0) && (0..SIZE as i32).contains(&t.1);
        if hover.is_some() && inside && second && self.drag == Drag::None {
            self.right_click(t, f);
        }
        if hover.is_some() && inside && pressed && self.drag == Drag::None {
            // Leave the text field, if any: the keys are shortcuts again.
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            self.press(t, f, shift);
        } else if self.drag != Drag::None {
            self.drag_to(t, f);
        }
        if !down && self.drag != Drag::None {
            self.release(t);
        }
    }

    fn item_under(&self, t: (i32, i32)) -> Option<usize> {
        let p = self.project.as_ref()?;
        p.docs[&self.current].now.level.items.iter().rposition(|i| {
            let (w, h, _) = p.rom.pattern(i.code);
            (i.x as i32..i.x as i32 + w as i32).contains(&t.0) && (i.y as i32..i.y as i32 + h as i32).contains(&t.1)
        })
    }
    fn gate_under(&self, f: Vec2) -> Option<usize> {
        let a = &self.project.as_ref()?.docs[&self.current].now;
        let near = |g: &Gate| (vec2(g.x as f32, g.y as f32) / 8.0 - f).length();
        let best = a.gates[self.gate_set].iter().enumerate().min_by(|x, y| near(x.1).total_cmp(&near(y.1)))?;
        (near(best.1) < 2.5).then_some(best.0)
    }
    fn drop_under(&self, f: Vec2) -> Option<usize> {
        let a = &self.project.as_ref()?.docs[&self.current].now;
        let near = |z: &Zone| (vec2(z.drop.0 as f32, z.drop.1 as f32) - f).length() < (8.0 / self.zoom).max(1.0);
        // The selected zone first: several zones may share a point.
        self.picked.filter(|&n| a.zones.get(n).is_some_and(near)).or_else(|| a.zones.iter().position(near))
    }
    fn zone_under(&self, t: (i32, i32)) -> Option<usize> {
        let a = &self.project.as_ref()?.docs[&self.current].now;
        let r = |v: i32, s: u8, l: u8| (s as i32 * 2..(s as i32 + l as i32) * 2).contains(&v);
        a.zones.iter().position(|z| r(t.0, z.x, z.w) && r(t.1, z.y, z.h))
    }

    fn right_click(&mut self, t: (i32, i32), f: Vec2) {
        match self.tool {
            Tool::Items => {
                if let Some(n) = self.item_under(t) {
                    self.edit(|a| {
                        a.level.items.remove(n);
                    });
                }
            }
            Tool::Objects => self.remove_object(t),
            Tool::Path => self.delete_area(f),
            Tool::Road => self.remove_point(f),
            Tool::Starts => {}
            Tool::Gates => {
                if let Some(n) = self.gate_under(f) {
                    self.delete_picked(n);
                }
            }
            Tool::Zones => {
                if let Some(n) = self.drop_under(f).or(self.zone_under(t)) {
                    self.delete_picked(n);
                }
            }
            _ => {
                if let Some(tile) = self.doc().and_then(|d| d.now.level.tile(t.0, t.1)) {
                    self.stamp = Stamp::one(tile);
                }
            }
        }
    }

    fn dab(&mut self, t: (i32, i32)) {
        let (s, size, sym) = (self.stamp.clone(), self.size, self.symmetry);
        let Some(d) = self.doc() else { return };
        if s.tiles.len() == 1 {
            d.disc(t.0, t.1, size, s.tiles[0], sym);
        } else {
            d.stamp(t.0 - s.w as i32 / 2, t.1 - s.h as i32 / 2, &s, sym);
        }
    }

    fn press(&mut self, t: (i32, i32), f: Vec2, shift: bool) {
        let (sym, stamp, set) = (self.symmetry, self.stamp.clone(), self.gate_set);
        if let Some(d) = self.doc() {
            d.begin();
        }
        self.drag = match self.tool {
            Tool::Pencil => {
                self.dab(t);
                Drag::Paint(t)
            }
            Tool::Rectangle => Drag::Rectangle(t),
            Tool::Select => {
                self.selection = Some((t, t));
                Drag::Select(t)
            }
            Tool::Fill => {
                if let Some(d) = self.doc() {
                    d.fill(t.0, t.1, &stamp, sym);
                    d.end();
                }
                Drag::None
            }
            Tool::Objects => {
                self.lay_object(t);
                Drag::None
            }
            Tool::Road => self.press_road(f).map_or(Drag::None, Drag::Point),
            Tool::Path | Tool::Starts => self.press_route(t, f, shift).map_or(Drag::None, Drag::Route),
            Tool::Items => {
                let mut n = self.item_under(t);
                if n.is_none() {
                    let code = self.code;
                    let p = self.project.as_mut().unwrap();
                    let (w, h, _) = p.rom.pattern(code);
                    let size = (w as i32, h as i32);
                    let doc = p.docs.get_mut(&self.current).unwrap();
                    let first = doc.now.level.items.len();
                    if first >= level::MAX_ITEMS {
                        self.status = format!("No more than {} items.", level::MAX_ITEMS);
                    } else {
                        doc.add_item(code, t.0 - size.0 / 2, t.1 - size.1 / 2, size, sym);
                        // Moving at once would break the symmetry.
                        n = (sym == Symmetry::None && doc.now.level.items.len() > first).then_some(first);
                    }
                }
                match (n, self.doc()) {
                    (Some(n), Some(d)) => {
                        let i = d.now.level.items[n];
                        Drag::Item(n, (t.0 - i.x as i32, t.1 - i.y as i32))
                    }
                    (_, Some(d)) => {
                        d.end();
                        Drag::None
                    }
                    _ => Drag::None,
                }
            }
            Tool::Gates => {
                self.picked = self.gate_under(f);
                let len = self.doc().map_or(0, |d| d.now.gates[set].len());
                let most = self.gates_max();
                if self.picked.is_none() && len < most {
                    let g = Gate { x: (f.x * 8.0) as u16, y: (f.y * 8.0) as u16, angle: 0 };
                    self.edit(|a| a.gates[set].push(g));
                    self.picked = Some(len);
                } else if self.picked.is_none() {
                    self.status = format!("No more than {most} gates per set.");
                }
                self.picked.map_or(Drag::None, Drag::Gate)
            }
            Tool::Zones => match self.drop_under(f) {
                Some(n) => {
                    self.picked = Some(n);
                    Drag::Drop(n)
                }
                None => Drag::Zone(t),
            },
        };
        if self.drag == Drag::None
            && let Some(d) = self.doc()
        {
            d.end();
        }
    }

    fn drag_to(&mut self, t: (i32, i32), f: Vec2) {
        let set = self.gate_set;
        match self.drag {
            Drag::Paint(last) if last != t => {
                let n = (t.0 - last.0).abs().max((t.1 - last.1).abs());
                for i in 1..=n {
                    self.dab((last.0 + (t.0 - last.0) * i / n, last.1 + (t.1 - last.1) * i / n));
                }
                self.drag = Drag::Paint(t);
            }
            Drag::Select(from) => self.selection = Some((from, t)),
            Drag::Route(grab) => self.drag_route(grab, f),
            Drag::Point(n) => self.drag_point(n, f),
            Drag::Item(n, grab) => {
                let p = self.project.as_mut().unwrap();
                let d = p.docs.get_mut(&self.current).unwrap();
                let old = d.now.level.items[n];
                let (w, h, _) = p.rom.pattern(old.code);
                let mut new = old;
                new.x = (t.0 - grab.0).clamp(0, (SIZE - w) as i32) as u8;
                new.y = (t.1 - grab.1).clamp(0, (SIZE - h) as i32) as u8;
                if new != old {
                    d.edit(|a| a.level.items[n] = new);
                }
            }
            Drag::Gate(n) => {
                let c = |v: f32| (v * 8.0).round().clamp(0.0, 1023.0) as u16;
                if let Some(d) = self.doc() {
                    let g = d.now.gates[set][n];
                    if (g.x, g.y) != (c(f.x), c(f.y)) {
                        d.edit(|a| (a.gates[set][n].x, a.gates[set][n].y) = (c(f.x), c(f.y)));
                    }
                }
            }
            Drag::Drop(n) => {
                let c = |v: f32| v.round().clamp(0.0, 127.0) as u8;
                if let Some(d) = self.doc()
                    && d.now.zones[n].drop != (c(f.x), c(f.y))
                {
                    d.edit(|a| a.zones[n].drop = (c(f.x), c(f.y)));
                }
            }
            _ => {}
        }
    }

    fn release(&mut self, t: (i32, i32)) {
        let (sym, stamp) = (self.symmetry, self.stamp.clone());
        match self.drag {
            Drag::Rectangle(from) => {
                if let Some(d) = self.doc() {
                    d.rectangle(from, t, &stamp, sym);
                }
            }
            Drag::Route(grab) => self.release_route(grab, t),
            Drag::Point(_) => self.release_point(),
            Drag::Zone(from) => {
                if from == t {
                    self.picked = self.zone_under(t);
                } else {
                    let (x0, y0, x1, y1) = span(from, t);
                    let (x, y) = (x0 / 2, y0 / 2);
                    let z = Zone { x: x as u8, y: y as u8, w: (x1 / 2 - x + 1) as u8, h: (y1 / 2 - y + 1) as u8, drop: (SHINE.0 as u8, SHINE.1 as u8) };
                    let n = self.doc().map_or(0, |d| d.now.zones.len());
                    if n < ZONES_MAX {
                        // First, so that it wins over the zones it covers.
                        self.edit(|a| a.zones.insert(0, z));
                        self.picked = Some(0);
                    } else {
                        self.status = format!("No more than {ZONES_MAX} zones.");
                    }
                }
            }
            _ => {}
        }
        self.drag = Drag::None;
        if let Some(d) = self.doc() {
            d.end();
        }
    }

    fn paint(&mut self, ui: &egui::Ui, view: Rect, hover: Option<Pos2>) {
        let Some(p) = &self.project else { return };
        let a = &p.docs[&self.current].now;
        let g = ui.painter_at(view);
        let o = view.min + self.origin;
        let z = self.zoom;
        let at = |x: f32, y: f32| o + vec2(x, y) * z;
        let block = |x: i32, y: i32, w: i32, h: i32| Rect::from_min_size(at(x as f32, y as f32), vec2(w as f32, h as f32) * z);
        let whole = block(0, 0, 128, 128);
        if self.show_outside {
            let t = &p.skins[&(a.level.theme, a.level.background)].outside;
            g.image(t.id(), view, Rect::from_min_max(((view.min - o) / z).to_pos2(), ((view.max - o) / z).to_pos2()), Color32::WHITE);
            g.rect_stroke(whole, 0.0, Stroke::new(2.0, Color32::from_black_alpha(170)), StrokeKind::Outside);
        } else {
            dots(&g, view);
            g.add(look::shadow().as_shape(whole, egui::CornerRadius::ZERO));
        }
        if let Some(t) = &self.map {
            g.image(t.id(), whole, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
        }
        if self.show_grid {
            let step = if z >= 12.0 { 1 } else { 8 };
            let line = Stroke::new(1.0, Color32::from_black_alpha(70));
            for i in (0..=128).step_by(step) {
                g.vline(at(i as f32, 0.0).x, whole.y_range(), line);
                g.hline(whole.x_range(), at(0.0, i as f32).y, line);
            }
        }
        let frame = |r: Rect, c: Color32| {
            g.rect_stroke(r, 0.0, Stroke::new(3.0, Color32::BLACK), StrokeKind::Middle);
            g.rect_stroke(r, 0.0, Stroke::new(1.5, c), StrokeKind::Middle);
        };
        let dot = |c: Pos2, text: &str, color: Color32| {
            g.circle(c, 9.0, color, Stroke::new(1.5, Color32::BLACK));
            g.text(c, Align2::CENTER_CENTER, text, FontId::proportional(11.0), Color32::BLACK);
        };
        if self.current == Id::Arena && self.show_starts {
            for (i, s) in p.arena_starts().into_iter().enumerate() {
                dot(at(s.0 as f32 / 8.0, s.1 as f32 / 8.0), ["P1", "P2"][i], Color32::from_rgb(150, 230, 150));
            }
        } else if self.current != Id::Arena && (self.show_starts || self.tool == Tool::Starts) {
            self.paint_starts(&g, &at);
        }
        if self.show_starts && p.has_gates(self.current) {
            dot(at(SHINE.0 as f32, SHINE.1 as f32), "S", Color32::from_rgb(255, 230, 90));
        }
        if self.tool == Tool::Path {
            self.paint_path(&g, &at);
        }
        if self.tool == Tool::Road {
            self.paint_road(&g, &at);
        }
        let Some(p) = &self.project else { return };
        let a = &p.docs[&self.current].now;
        match self.tool {
            Tool::Gates => {
                for (i, gate) in a.gates[self.gate_set].iter().enumerate() {
                    let c = at(gate.x as f32 / 8.0, gate.y as f32 / 8.0);
                    let r = degrees(gate.angle).to_radians();
                    let side = vec2(r.cos(), r.sin()) * 3.0 * z;
                    let color = if self.picked == Some(i) { Color32::WHITE } else { Color32::from_rgb(255, 190, 40) };
                    g.line_segment([c - side, c + side], Stroke::new(5.0, Color32::BLACK));
                    g.line_segment([c - side, c + side], Stroke::new(3.0, color));
                    g.circle(c - side, 5.0, color, Stroke::new(1.5, Color32::BLACK));
                    g.circle(c + side, 5.0, color, Stroke::new(1.5, Color32::BLACK));
                    dot(c, &(i + 1).to_string(), color);
                }
            }
            Tool::Zones => {
                for (i, q) in a.zones.iter().enumerate() {
                    let on = self.picked == Some(i);
                    let color = if on { Color32::WHITE } else { Color32::from_rgb(255, 120, 220) };
                    let r = block(q.x as i32 * 2, q.y as i32 * 2, q.w as i32 * 2, q.h as i32 * 2).shrink(1.5);
                    g.rect_filled(r, 0.0, color.gamma_multiply(if on { 0.25 } else { 0.08 }));
                    frame(r, color);
                    let d = at(q.drop.0 as f32, q.drop.1 as f32);
                    g.line_segment([r.center(), d], Stroke::new(1.5, color));
                    g.text(r.center(), Align2::CENTER_CENTER, format!("{}", i + 1), FontId::proportional(16.0), color);
                    dot(d, &(i + 1).to_string(), color);
                }
            }
            _ => {}
        }
        if let Some((s, e)) = self.selection {
            let (x0, y0, x1, y1) = span(s, e);
            frame(block(x0, y0, x1 - x0 + 1, y1 - y0 + 1), Color32::WHITE);
        }
        let cursor = hover.or(ui.input(|i| i.pointer.latest_pos()).filter(|_| self.drag != Drag::None));
        let Some(pos) = cursor else { return };
        let f = self.tile_at(view, pos);
        let t = (f.x.floor() as i32, f.y.floor() as i32);
        match (self.drag, self.tool) {
            (Drag::Rectangle(from) | Drag::Zone(from) | Drag::Route(Grab::New(from)), _) => {
                let (x0, y0, x1, y1) = span(from, t);
                frame(block(x0, y0, x1 - x0 + 1, y1 - y0 + 1), ACCENT);
            }
            (_, Tool::Pencil) => {
                let (w, h) = if self.stamp.tiles.len() == 1 { (self.size, self.size) } else { (self.stamp.w as i32, self.stamp.h as i32) };
                let (dx, dy) = if self.stamp.tiles.len() == 1 { ((w - 1) / 2, (h - 1) / 2) } else { (w / 2, h / 2) };
                for (x, y) in self.symmetry.images(t.0 - dx, t.1 - dy, w, h) {
                    frame(block(x, y, w, h), ACCENT);
                }
            }
            (_, Tool::Objects) => self.paint_object(&g, t, &at),
            (Drag::None, Tool::Items) if self.item_under(t).is_none() => {
                let (w, h, _) = p.rom.pattern(self.code);
                let (w, h) = (w as i32, h as i32);
                for (x, y) in self.symmetry.images(t.0 - w / 2, t.1 - h / 2, w, h) {
                    frame(block(x, y, w, h), ACCENT);
                }
            }
            (_, Tool::Rectangle | Tool::Fill | Tool::Select) => frame(block(t.0, t.1, 1, 1), ACCENT),
            _ => {}
        }
        if let Some(tile) = a.level.tile(t.0, t.1) {
            let s = p.skins[&(a.level.theme, a.level.background)].theme.surface[tile as usize];
            let text = format!("{}, {}    {}    tile {tile:02X}", t.0, t.1, capital(theme::surface_name(s)));
            let galley = g.layout_no_wrap(text, FontId::proportional(12.5), TEXT);
            let size = vec2(galley.size().x + 38.0, 30.0);
            let r = Rect::from_min_size(view.left_bottom() + vec2(12.0, -12.0 - size.y), size);
            g.rect(r, 10.0, PANEL, Stroke::new(1.0, LINE), StrokeKind::Inside);
            g.circle_filled(r.left_center() + vec2(15.0, 0.0), 5.0, surface_color(s));
            g.galley(r.left_center() + vec2(28.0, -galley.size().y / 2.0), galley, TEXT);
        }
    }

    fn dialog(ctx: &egui::Context, sign: &str, color: Color32, title: &str, text: &str, buttons: impl FnOnce(&mut egui::Ui) -> i32) -> i32 {
        let m = egui::Modal::new(egui::Id::new("dialog")).frame(Frame::window(&ctx.style()).inner_margin(22)).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(sign).size(26.0).color(color));
                ui.label(RichText::new(title).font(look::title_font(21.0)).color(Color32::WHITE));
            });
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| ui.label(text));
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), buttons).inner
        });
        if m.inner == 0 && m.should_close() { 1 } else { m.inner }
    }

    fn about(&mut self, ctx: &egui::Context) {
        let m = egui::Modal::new(egui::Id::new("about")).frame(Frame::window(&ctx.style()).inner_margin(22)).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
                look::logo(ui.painter(), r.min, 64.0);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new("SMK Editor").font(look::title_font(25.0)).color(Color32::WHITE));
                    ui.label(RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION"))).color(MUTED));
                    ui.label(RichText::new("by Pixel / Edena").color(MUTED));
                });
            });
            ui.add_space(8.0);
            ui.label("Tracks, battle arenas and backgrounds of Super Mario Kart and Super Mario Kart Deluxe.");
            ui.hyperlink_to(format!("{}  Source code and guide", icon::GITHUB_LOGO), env!("CARGO_PKG_REPOSITORY"));
            ui.add_space(6.0);
            let small = |t: &str| RichText::new(t).size(12.0).color(MUTED);
            ui.label(small("Free software, GPL 3 or later, without any warranty."));
            ui.label(small("Data formats learnt from Epic Edit. Icons: Phosphor. Fonts: Noto Sans, Barlow Semi Condensed. Emulator core, a separate program: snes9x2010."));
            ui.label(small("Super Mario Kart belongs to Nintendo. This project is not affiliated with it."));
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let close = ui.add(look::primary(icon::CHECK, "Close")).clicked();
                #[cfg(target_os = "linux")]
                if !crate::desktop::is_installed() {
                    let b = ui.button(format!("{}  Add to the applications menu", icon::SQUARES_FOUR));
                    let help = "Three small files in your personal folder. The desktop then shows the icon of SMK Editor in its menu and in the taskbar.";
                    if look::tip(b, "Add to the applications menu", "", help).clicked() {
                        match crate::desktop::install() {
                            Ok(()) => self.status = "Added to the applications menu: open SMK Editor again to see its icon in the taskbar".into(),
                            Err(e) => self.error = Some(e),
                        }
                    }
                }
                close
            }).inner
        });
        if m.inner || m.should_close() {
            self.ask = None;
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        // Result of a dialog: 0 nothing yet, 1 cancel, 2 go on
        let choice = |b: bool, n: i32| if b { n } else { 0 };
        if let Some(e) = &self.error {
            let done = Self::dialog(ctx, icon::WARNING_CIRCLE, BAD, "Not possible", e, |ui| choice(ui.add(look::primary(icon::CHECK, "OK")).clicked(), 1));
            if done != 0 {
                self.error = None;
            }
            return;
        }
        let Some(ask) = self.ask.clone() else { return };
        if let Ask::Emulator = ask {
            let file = format!("snes9x2010_libretro.{}", std::env::consts::DLL_EXTENSION);
            let text = format!("Testing a track needs a libretro core for the Super Nintendo, the same as in RetroArch.\n\nPut {file} next to SMK Editor, or choose a core you already have.");
            let done = Self::dialog(ctx, icon::GAME_CONTROLLER, ACCENT, "Emulator needed", &text, |ui| {
                choice(ui.add(look::primary(icon::FOLDER_OPEN, "Choose a core")).clicked(), 2) + choice(ui.button("Cancel").clicked(), 1)
            });
            if done != 0 {
                self.ask = None;
            }
            if done == 2 {
                self.choose_emulator(ctx);
            }
            return;
        }
        if let Ask::About = ask {
            self.about(ctx);
            return;
        }
        if matches!(ask, Ask::AddTrack | Ask::AddArena) {
            if let Ask::AddTrack = ask { self.add_dialog(ctx) } else { self.arena_dialog(ctx) }
            return;
        }
        let (title, text, yes) = match ask {
            Ask::Open(_) => ("Open another ROM?", "Your last changes were not exported: they will be lost.", "Open anyway"),
            Ask::Quit => ("Quit?", "Your last changes were not exported: they will be lost.", "Quit anyway"),
            Ask::Emulator | Ask::About | Ask::AddTrack | Ask::AddArena => return,
            Ask::RemoveTrack(_) => ("Delete it?", "It leaves the menus of the game. This cannot be undone.", "Delete"),
            Ask::RemoveSky(_) => ("Delete this background?", "The tracks that show it go back to the background of their scenery.", "Delete"),
            Ask::RemoveArena => ("Remove the arena?", "The additional arena leaves the battle menu. This cannot be undone.", "Remove"),
        };
        let done = Self::dialog(ctx, icon::QUESTION, WARN, title, text, |ui| choice(ui.add(look::danger(yes)).clicked(), 2) + choice(ui.button("Cancel").clicked(), 1));
        if done == 2 {
            self.ask = None;
            match ask {
                Ask::Emulator | Ask::About | Ask::AddTrack | Ask::AddArena => {}
                Ask::RemoveTrack(id) => self.remove_track(id, ctx),
                Ask::RemoveSky(t) => self.remove_sky(t),
                Ask::Open(path) => self.do_open(path, ctx),
                Ask::Quit => {
                    self.quit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Ask::RemoveArena => {
                    let first = self.project.as_ref().map(|p| p.first(true));
                    if self.current == Id::Arena
                        && let Some(id) = first
                    {
                        self.go(id, ctx);
                    }
                    if let Some(p) = &mut self.project {
                        p.docs.remove(&Id::Arena);
                    }
                }
            }
        } else if done == 1 {
            self.ask = None;
        }
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

fn outline(on: bool) -> Stroke {
    if on { Stroke::new(2.0, ACCENT) } else { Stroke::new(1.0, LINE) }
}

/// Discreet pattern behind the map.
fn dots(g: &egui::Painter, view: Rect) {
    for y in (0..(view.height() / 26.0) as i32 + 1).map(|v| v as f32 * 26.0 + 13.0) {
        for x in (0..(view.width() / 26.0) as i32 + 1).map(|v| v as f32 * 26.0 + 13.0) {
            g.rect_filled(Rect::from_center_size(view.min + vec2(x, y), Vec2::splat(2.0)), 1.0, Color32::from_rgb(33, 39, 60));
        }
    }
}

/// Road drawn around the welcome card.
fn circuit(g: &egui::Painter, view: Rect) {
    let n = 240;
    let (c, r) = (view.center(), view.size() * vec2(0.4, 0.37));
    let points: Vec<Pos2> = (0..n)
        .map(|i| {
            let a = i as f32 * std::f32::consts::TAU / n as f32;
            let k = 1.0 + 0.09 * (3.0 * a + 0.6).sin() + 0.05 * (5.0 * a).cos();
            c + vec2(a.cos() * r.x, a.sin() * r.y) * k
        })
        .collect();
    let line = |w: f32, color: Color32| g.add(egui::Shape::closed_line(points.clone(), Stroke::new(w, color)));
    line(64.0, Color32::from_rgb(42, 49, 75));
    line(56.0, Color32::from_rgb(25, 30, 47));
    for i in (0..n).step_by(6) {
        g.line_segment([points[i], points[(i + 2) % n]], Stroke::new(3.0, ACCENT.gamma_multiply(0.55)));
    }
}

/// "12 / 41" and a bar.
fn gauge(ui: &mut egui::Ui, n: usize, max: usize) {
    let color = if n > max { BAD } else if n == max { WARN } else { ACCENT };
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{n} / {max}")).font(look::bold(14.0)).color(Color32::WHITE));
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
        ui.painter().rect_filled(r, 3.0, look::BG);
        let done = Rect::from_min_size(r.min, vec2(r.width() * (n as f32 / max as f32).min(1.0), r.height()));
        ui.painter().rect_filled(done, 3.0, color);
    });
}

/// Track of the list: picture and name. Returns true when clicked.
fn track_card(ui: &mut egui::Ui, p: &mut Project, id: Id, name: &str, current: Id, movable: bool, renaming: &mut Option<Renaming>) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(115.0, 138.0), if movable { Sense::click_and_drag() } else { Sense::click() });
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, id == current, name));
    let mut typed = renaming.as_mut().filter(|n| n.id == id);
    if typed.is_none() && !ui.is_rect_visible(rect) {
        return r;
    }
    ui.painter().rect(rect, 11.0, if r.hovered() { RAISED } else { CARD }, outline(id == current), StrokeKind::Inside);
    let pic = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::splat(103.0));
    if let Some(t) = p.thumbnail(id, ui.ctx()) {
        egui::Image::new((t, pic.size())).corner_radius(7).paint_at(ui, pic);
    }
    let mut done = false;
    if let Some(n) = &mut typed {
        let field = Rect::from_min_max(pos2(rect.left() + 4.0, rect.bottom() - 29.0), rect.max - Vec2::splat(4.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field));
        let edit = egui::TextEdit::singleline(&mut n.text).char_limit(p.name_max(id)).font(FontId::proportional(12.0)).desired_width(field.width() - 8.0).margin(Margin::symmetric(4, 4));
        let mut out = edit.show(&mut child);
        if out.response.changed() {
            n.text = tracks::clean_name(&n.text);
        }
        if !n.started {
            n.started = true;
            out.response.request_focus();
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n.text.chars().count()));
            out.state.cursor.set_char_range(Some(all));
            out.state.store(ui.ctx(), out.response.id);
        } else if out.response.lost_focus() {
            done = true;
            // Nothing typed: the name stays.
            let text = n.text.trim();
            if !text.is_empty()
                && text != name
                && let Some(d) = p.docs.get_mut(&id)
            {
                d.edit(|a| a.name = text.into());
            }
        }
    } else {
        let color = if id == current { ACCENT } else { TEXT };
        let mut job = egui::text::LayoutJob::simple_singleline(name.into(), FontId::proportional(12.0), color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(103.0);
        let text = ui.painter().layout_job(job);
        ui.painter().galley(pos2(rect.center().x - text.size().x / 2.0, rect.bottom() - 25.0), text, color);
    }
    if done {
        *renaming = None;
    }
    if p.docs.get(&id).is_some_and(|d| d.is_modified()) {
        ui.painter().circle(pic.right_top() + vec2(-8.0, 8.0), 5.0, ACCENT, Stroke::new(1.5, ON_ACCENT));
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Right click on a track of the list
fn card_menu(ui: &mut egui::Ui, p: &Project, id: Id, deed: &mut Option<Deed>, ask: &mut Option<Ask>) {
    let menu = p.menu_of(id);
    if !matches!(id, Id::Track(_)) && ui.add(egui::Button::new(format!("{}  Rename", icon::PENCIL_SIMPLE)).shortcut_text("F2")).clicked() {
        *deed = Some(Deed::Rename(id));
    }
    if let Some(home) = menu.home(id)
        && menu.can_move(id, home)
        && ui.button(format!("{}  Back to its own place", icon::ARROW_U_UP_LEFT)).clicked()
    {
        *deed = Some(Deed::Move(id, home));
    }
    let delete = |ui: &mut egui::Ui, t: &str| ui.button(format!("{}  {t}", icon::TRASH)).clicked();
    match id {
        Id::Arena => if delete(ui, "Delete") { *ask = Some(Ask::RemoveArena) },
        Id::Added(_) => if delete(ui, "Delete") { *ask = Some(Ask::RemoveTrack(id)) },
        Id::Track(_) if menu.can_remove(id) => if delete(ui, "Take it out of the menus") { *deed = Some(Deed::TakeOut(id)) },
        Id::Track(_) => {
            let why = if p.is_race(id) { "A cup always has five races. To take this one out, drop one of your tracks on it." } else { "The pages of the game have no empty place. To take this arena out, drop one of yours on it." };
            ui.set_max_width(230.0);
            ui.label(RichText::new(why).size(12.0).color(MUTED));
        }
    }
}

/// Title of a section of the list, or of a page in it
fn fold_line(ui: &mut egui::Ui, title: &str, open: bool, inner: bool, added: usize, count: usize) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), if inner { 24.0 } else { 30.0 }), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::CollapsingHeader, true, open, title));
    let color = if r.hovered() { Color32::WHITE } else if inner { MUTED } else { TEXT };
    let (x, font) = if inner { (12.0, look::bold(13.0)) } else { (2.0, look::title_font(15.5)) };
    let at = |x: f32| rect.left_center() + vec2(x, 0.0);
    ui.painter().text(at(x), Align2::LEFT_CENTER, if open { icon::CARET_DOWN } else { icon::CARET_RIGHT }, FontId::proportional(if inner { 11.0 } else { 13.0 }), MUTED);
    ui.painter().text(at(x + if inner { 17.0 } else { 20.0 }), Align2::LEFT_CENTER, title, font, color);
    let total = ui.painter().text(rect.right_center() - vec2(4.0, 0.0), Align2::RIGHT_CENTER, count, FontId::proportional(12.0), MUTED);
    if added > 0 {
        let text = if added == count { "added".into() } else { format!("{added} added  /") };
        ui.painter().text(total.left_center() - vec2(6.0, 0.0), Align2::RIGHT_CENTER, text, FontId::proportional(11.5), ACCENT);
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The same with its contents, shown or not. `show`: open it now.
#[allow(clippy::too_many_arguments)]
fn fold(ui: &mut egui::Ui, id: impl std::hash::Hash, title: &str, inner: bool, added: usize, count: usize, open: bool, show: bool, body: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let id = ui.make_persistent_id(id);
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open);
    if show {
        state.set_open(true);
    }
    let r = fold_line(ui, title, state.is_open(), inner, added, count);
    if r.clicked() {
        state.toggle(ui);
    }
    // Something dragged that stays on the title opens it.
    let since = id.with("since");
    if r.dnd_hover_payload::<Id>().is_some() {
        let now = ui.input(|i| i.time);
        let start = ui.data_mut(|d| *d.get_temp_mut_or(since, now));
        if now - start > 0.5 {
            state.set_open(true);
        }
    } else {
        ui.data_mut(|d| d.remove::<f64>(since));
    }
    state.show_body_unindented(ui, body);
    r
}

/// Free place of a cup or of a page of arenas.
fn free_card(ui: &mut egui::Ui, enabled: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(115.0, 138.0), if enabled { Sense::click() } else { Sense::hover() });
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, "Free place"));
    let color = if r.hovered() && enabled { ACCENT } else { MUTED.gamma_multiply(0.6) };
    let edge = rect.shrink(1.0);
    let points = [edge.left_top(), edge.right_top(), edge.right_bottom(), edge.left_bottom(), edge.left_top()];
    ui.painter().extend(egui::Shape::dashed_line(&points, Stroke::new(1.0, color), 5.0, 4.0));
    ui.painter().text(rect.center() - vec2(0.0, 10.0), Align2::CENTER_CENTER, icon::PLUS, FontId::proportional(24.0), color);
    ui.painter().text(rect.center() + vec2(0.0, 18.0), Align2::CENTER_CENTER, "Free place", FontId::proportional(12.0), color);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Add one here")
}

fn tile_uv(t: u8) -> Rect {
    Rect::from_min_size(pos2((t % 16) as f32, (t / 16) as f32) / 16.0, Vec2::splat(1.0 / 16.0))
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit && self.project.as_ref().is_some_and(Project::is_modified) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.ask = Some(Ask::Quit);
        }
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone())) {
            self.ask_open(Some(path), ctx);
        }
        self.poll_job(ctx);
        if self.project.as_mut().is_some_and(Project::sync_skies) {
            self.map_key = None;
        }
        if self.play.is_some() {
            self.play_view(ctx);
        } else {
            self.shortcuts(ctx);
            self.ensure_skin(ctx);
            self.top_bar(ctx);
            if self.project.is_none() {
                self.welcome(ctx);
            } else if self.tab == Tab::Backgrounds {
                self.backgrounds_tab(ctx);
            } else {
                self.track_panel(ctx);
                self.side_panel(ctx);
                self.ensure_skin(ctx);
                self.canvas(ctx);
            }
        }
        self.dialogs(ctx);
        // Used by the automatic tests: a few frames, then success.
        if let Some(n) = &mut self.smoke {
            *n += 1;
            if *n > 5 {
                println!("smoke test: OK");
                self.quit = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        }
    }
}
