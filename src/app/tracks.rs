//! Tracks added to the game: their list, the dialog that makes them, their name and place in the menus.
use super::*;
use smk_core::circuit::{self, Plan};
use smk_core::extra::{self, Extra, Info};
use smk_core::menus::Menu;
use smk_core::route::{Route, Starts};
use smk_core::{background, battle, gallery};
use std::rc::Rc;

/// Kinds of ground for the road, and around it
pub(super) type Grounds = Rc<(Vec<u8>, Vec<u8>)>;

/// A cup with its pages, or a page of arenas, as in the menus of the game
pub(super) struct Section {
    pub title: String,
    pub pages: Vec<Page>,
}
pub(super) struct Page {
    /// In its section
    pub title: String,
    /// Alone, out of the list
    pub full: String,
    pub cards: Vec<Card>,
}
pub(super) struct Card {
    /// `None`: free place, where one can be added
    pub track: Option<(Id, String)>,
    /// Place in the menus. `None` if nothing else can be put there
    pub slot: Option<usize>,
}

impl Card {
    fn fixed(id: Id, name: String) -> Card {
        Card { track: Some((id, name)), slot: None }
    }
    pub(super) fn id(&self) -> Option<Id> {
        self.track.as_ref().map(|t| t.0)
    }
}
impl Page {
    pub(super) fn has(&self, id: Id) -> bool {
        self.cards.iter().any(|c| c.id() == Some(id))
    }
    /// Tracks that are not in the game
    pub(super) fn additions(&self) -> usize {
        self.cards.iter().filter(|c| c.id().is_some_and(|i| !matches!(i, Id::Track(_)))).count()
    }
    pub(super) fn count(&self) -> usize {
        self.cards.iter().filter(|c| c.track.is_some()).count()
    }
}

/// The races, then the arenas, at their places in the menus
pub(super) fn menus(rom: &Rom) -> [Menu<Id>; 2] {
    [false, true].map(|battle| {
        let moved = rom.moved.iter().filter(|m| rom.is_battle(m.track) == battle).map(|m| (m.slot, Id::Track(m.track)));
        let added = rom.extras.iter().enumerate().filter(|e| rom.is_battle(e.1.base) == battle).map(|(k, e)| (e.slot, Id::Added(k)));
        let own = extra::own(rom.kind, battle).into_iter().map(Id::Track).collect();
        Menu::new(own, extra::added_places(rom.kind, battle), moved.chain(added))
    })
}

impl Project {
    /// The races or the arenas in the order of the menus: in each cup, the page of the game, then the added one.
    pub(super) fn sections(&self, battle: bool) -> Vec<Section> {
        let kind = self.rom.kind;
        let menu = self.menu(battle);
        let first = extra::added_places(kind, battle);
        let rows = if battle { extra::arena_rows(kind) } else { extra::CUP };
        let cards = |from: usize| -> Vec<Card> { (from..from + rows).map(|s| Card { track: menu.get(s).map(|id| (id, self.title(id))), slot: Some(s) }).collect() };
        // The pages for the additions are shown once there is something to move there.
        let extended = menu.entries().any(|(s, id)| s < first || !matches!(id, Id::Track(_)));
        let mut out: Vec<Section> = vec![];
        if battle {
            for from in (first..extra::all_places(kind, true)).step_by(rows) {
                let (page, cards) = (extra::arena_page(kind, from), cards(from));
                let title = format!("Page {page}");
                out.push(Section { title: title.clone(), pages: vec![Page { title, full: format!("Battle, page {page}"), cards }] });
            }
            // Koopa Island ends the first page.
            if self.docs.contains_key(&Id::Arena) {
                out[0].pages[0].cards.push(Card::fixed(Id::Arena, self.title(Id::Arena)));
            }
            // One page after the last one used
            let used = menu.entries().filter(|e| e.0 < first).map(|e| e.0 / rows + 1).max().unwrap_or(0);
            for from in (0..first).step_by(rows).take(if extended { used + 1 } else { 0 }) {
                let (page, mut cards) = (extra::arena_page(kind, from), cards(from));
                // One free place is enough to add an arena: a page has up to ten.
                let mut free = 0;
                cards.retain(|c| c.track.is_some() || { free += 1; free == 1 });
                let title = format!("Page {page}");
                out.push(Section { title: title.clone(), pages: vec![Page { title, full: format!("Battle, page {page}"), cards }] });
            }
            return out;
        }
        for from in (first..extra::all_places(kind, false)).step_by(rows) {
            let (cup, page) = extra::cup(kind, from);
            let named = |title: String, cards| Page { full: format!("{cup}, {}", title.to_lowercase()), title, cards };
            let mut pages = vec![named(format!("Page {page}"), cards(from))];
            if extended && from - first < first {
                pages.push(named(format!("Page {}", extra::first_page(kind)), cards(from - first)));
            }
            // The mirror tracks are the same cups in another mode. The added tracks have none.
            if kind.is_deluxe() {
                let mirror = pages[0].cards.iter().filter_map(|c| if let Some((Id::Track(n), name)) = &c.track { Some(Card::fixed(Id::Track(n + 60), name.clone())) } else { None });
                let mirror = named("Mirror".into(), mirror.collect());
                pages.push(mirror);
            }
            out.push(Section { title: cup.into(), pages });
        }
        if let Some((name, list)) = self.tracks.last().filter(|g| g.0 == "Special") {
            let cards = list.iter().map(|(n, name)| Card::fixed(Id::Track(*n), name.clone())).collect();
            out.push(Section { title: name.clone(), pages: vec![Page { title: "Page 1".into(), full: name.clone(), cards }] });
        }
        out
    }
    /// Longest name of a track or an arena that is not in the game
    pub(super) fn name_max(&self, id: Id) -> usize {
        if id == Id::Arena { arena::NAME_MAX } else { extra::name_max(self.rom.kind, self.is_added_arena(id)) }
    }
    /// The mirror tracks, the special ones and Koopa Island have their place.
    pub(super) fn can_be_placed(&self, id: Id) -> bool {
        self.menu_of(id).place(id).is_some() || self.menu_of(id).home(id).is_some()
    }
    pub(super) fn menu(&self, battle: bool) -> &Menu<Id> {
        &self.menus[battle as usize]
    }
    /// The menu where this track is, or can be
    pub(super) fn menu_of(&self, id: Id) -> &Menu<Id> {
        self.menu(!self.is_race(id))
    }
    pub(super) fn place_name(&self, battle: bool, slot: usize) -> String {
        if battle { extra::arena_place_name(self.rom.kind, slot) } else { extra::place_name(self.rom.kind, slot) }
    }
    /// Put a track at a place of the menus; that of this place takes the old one. Says what was done.
    pub(super) fn move_track(&mut self, id: Id, slot: usize) -> Result<String, &'static str> {
        let battle = !self.is_race(id);
        let menu = &mut self.menus[battle as usize];
        if !menu.can_move(id, slot) {
            let stuck = menu.place(id).is_some_and(|s| s != slot) && menu.get(slot).is_none();
            return if stuck { Err(if battle { "The pages of the game have no empty place: drop it on another arena to exchange them." } else { "A cup always has five races: drop it on another track to exchange them." }) } else { Err("") };
        }
        let other = menu.move_to(id, slot);
        Ok(match other {
            Some(o) => format!("{} and {} exchanged", self.title(id), self.title(o)),
            None => format!("{} moved: {}", self.title(id), self.place_name(battle, slot)),
        })
    }
    /// Cup or page of a track
    pub(super) fn page_of(&self, id: Id) -> Option<String> {
        self.sections(!self.is_race(id)).into_iter().flat_map(|s| s.pages).find(|p| p.has(id)).map(|p| p.full).or_else(|| Some("Out of the menus".into()))
    }
    /// First race or arena of the game
    pub(super) fn first(&self, battle: bool) -> Id {
        Id::Track(self.tracks.iter().find(|g| self.rom.is_battle(g.1[0].0) == battle).unwrap_or(&self.tracks[0]).1[0].0)
    }

    /// Track of the game that this one is, or uses
    pub(super) fn base(&self, id: Id) -> Option<usize> {
        match id {
            Id::Arena => None,
            Id::Added(_) => self.docs.get(&id)?.now.extra.map(|e| e.base),
            Id::Track(n) => Some(n),
        }
    }
    pub(super) fn is_race(&self, id: Id) -> bool {
        self.base(id).is_some_and(|n| !self.rom.is_battle(n))
    }
    pub(super) fn added(&self) -> Vec<Id> {
        let mut out: Vec<Id> = self.docs.keys().copied().filter(|i| matches!(i, Id::Added(_))).collect();
        out.sort_by_key(|i| self.menu_of(*i).place(*i));
        out
    }
    pub(super) fn info(&self, id: Id) -> Option<Info> {
        self.docs.get(&id)?.now.extra
    }
    /// Added to the pages of the battle menu
    pub(super) fn is_added_arena(&self, id: Id) -> bool {
        matches!(id, Id::Added(_)) && self.base(id).is_some_and(|n| self.rom.is_battle(n))
    }
    /// Arenas with the gates of Gate Rush, and a place for the Shine
    pub(super) fn has_gates(&self, id: Id) -> bool {
        id == Id::Arena || self.rom.kind.is_deluxe() && self.is_added_arena(id)
    }
    fn free(&self, arenas: bool) -> Vec<usize> {
        if self.added().len() >= extra::ADDED_MAX {
            return vec![];
        }
        let mut free = self.menu(arenas).free();
        // The place that was clicked goes first.
        if let Some(k) = self.wanted.and_then(|w| free.iter().position(|s| *s == w)) {
            free[..=k].rotate_right(1);
        }
        free
    }
    pub(super) fn free_places(&self) -> Vec<usize> {
        self.free(false)
    }
    /// Put an arena in the first free place of the battle menu, whatever its own one is.
    pub(super) fn add_arena(&mut self, arena: Extra) -> Option<Id> {
        let slot = *self.free(true).first()?;
        self.wanted = None;
        let id = Id::Added(self.next_added);
        self.next_added += 1;
        let name = self.new_name(&arena.name, extra::name_max(self.rom.kind, true));
        self.docs.insert(id, Doc::added(Extra { name, ..arena }, false));
        self.menus[1].put(slot, id);
        Some(id)
    }
    /// Put a track in the first free place; its number, or `None` if the menus are full.
    pub(super) fn add_track(&mut self, name: &str, level: Level, base: usize, obstacles: bool) -> Option<Id> {
        let slot = *self.free_places().first()?;
        self.wanted = None;
        let id = Id::Added(self.next_added);
        self.next_added += 1;
        self.docs.insert(id, Doc::added(Extra { name: name.into(), slot, base, obstacles, level, gates: Default::default() }, false));
        self.menus[0].put(slot, id);
        Some(id)
    }
    /// A name that no added track has
    fn new_name(&self, start: &str, most: usize) -> String {
        let start = clean_name(start);
        let start = start[..start.len().min(most)].trim();
        let taken = |n: &str| self.added().iter().any(|i| self.docs[i].now.name == n);
        if !taken(start) {
            return start.into();
        }
        let start = start[..start.len().min(most - 3)].trim_end();
        (2..).map(|k| format!("{start} {k}")).find(|n| !taken(n)).unwrap()
    }
    pub(super) fn grounds(&mut self, id: u8) -> Grounds {
        if !self.grounds.contains_key(&id) {
            let read = || {
                let th = theme::load(&self.rom, id, id)?;
                circuit::grounds(&self.rom, id, &Lessons::load(&self.rom, id, &th)?)
            };
            let g = if id == circuit::RAINBOW { Default::default() } else { read().unwrap_or_default() };
            self.grounds.insert(id, Rc::new(g));
        }
        self.grounds[&id].clone()
    }

    // ---- landscapes

    /// Landscapes added to those of the game
    pub(super) fn own_skies(&self) -> Vec<u8> {
        self.skies.keys().copied().filter(|&t| background::custom_index(t).is_some()).collect()
    }
    /// Its number, or `None` if there are too many. The same one twice is only kept once.
    pub(super) fn add_sky(&mut self, sky: Sky, again: bool) -> Option<u8> {
        if let Some(t) = self.own_skies().into_iter().find(|t| !again && self.skies[t].now == sky) {
            return Some(t);
        }
        let t = (0..background::CUSTOM_MAX).map(background::custom).find(|t| !self.skies.contains_key(t))?;
        let k = background::custom_index(t)?;
        let list = &mut self.rom.landscapes;
        if k < list.len() { list[k] = sky.clone() } else { list.push(sky.clone()) }
        self.skies.insert(t, History::new(sky, false));
        self.strips.remove(&t);
        self.forget_colours(t);
        Some(t)
    }
    fn forget_colours(&mut self, t: u8) {
        self.skins.retain(|k, _| k.1 != t);
        self.thumbs.clear();
    }
    /// The ROM in memory follows the changes of the added landscapes. True if the colour of a sky changed.
    pub(super) fn sync_skies(&mut self) -> bool {
        let mut changed = vec![];
        for t in self.own_skies() {
            let k = background::custom_index(t).unwrap();
            let sky = &self.skies[&t];
            if self.synced.insert(t, sky.revision) != Some(sky.revision) {
                if self.rom.landscapes[k].palette[0] != sky.now.palette[0] {
                    changed.push(t);
                }
                self.rom.landscapes[k] = sky.now.clone();
            }
        }
        changed.iter().for_each(|&t| self.forget_colours(t));
        !changed.is_empty()
    }
}

/// Capitals, digits and spaces: what the menus of the game can write
pub(super) fn clean_name(s: &str) -> String {
    s.to_uppercase().chars().filter(|c| matches!(c, 'A'..='Z' | '0'..='9' | ' ')).take(extra::NAME_MAX).collect()
}

impl App {
    /// What can be added, in the dialog.
    pub(super) fn add_dialog(&mut self, ctx: &egui::Context) {
        let current = self.current;
        let Some(p) = &mut self.project else { return };
        let free = p.free_places().len();
        let themes: Vec<u8> = (0..p.rom.tables.themes as u8).map(|n| 2 * n).filter(|&t| t != circuit::RAINBOW && gallery::base(&p.rom, t).is_some()).collect();
        let copy = p.is_race(current).then(|| p.title(current));
        let (mut close, mut road, mut models, mut twin, mut back) = (false, None, vec![], false, None);
        let small = |t: &str| RichText::new(t).size(12.5).color(MUTED);
        let head = |ui: &mut egui::Ui, sign: &str, t: &str| {
            ui.add_space(8.0);
            ui.label(RichText::new(format!("{sign}  {t}")).font(look::bold(15.0)).color(Color32::WHITE));
        };
        let m = egui::Modal::new(egui::Id::new("add a track")).frame(Frame::window(&ctx.style()).inner_margin(22)).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.label(RichText::new("Add a track").font(look::title_font(22.0)).color(Color32::WHITE));
            ui.label(small(&format!("The tracks of the game stay as they are. {} {free} places left.", gallery::where_to_play(p.rom.kind))));
            head(ui, icon::ROAD_HORIZON, "Draw a road");
            ui.label(small("Choose the scenery: you get a loop to shape as you like. Borders, starts, finish line and computer karts follow."));
            ui.add_enabled_ui(free > 0, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for &t in &themes {
                        if ui.add(egui::Button::new(super::backgrounds::name(t)).min_size(vec2(126.0, 30.0))).clicked() {
                            road = Some(t);
                        }
                    }
                });
                head(ui, icon::SPARKLE, "Ready-made tracks");
                ui.label(small("Add them as they are, or change them afterwards."));
                ui.horizontal_wrapped(|ui| {
                    for (k, m) in gallery::TRACKS.iter().enumerate() {
                        let r = ui.add(egui::Button::new(m.name).min_size(vec2(171.0, 30.0)));
                        if r.on_hover_text(theme::name(m.theme)).clicked() {
                            models = vec![k];
                        }
                    }
                    let all = gallery::TRACKS.len();
                    if ui.add_enabled(free >= all, look::primary(icon::STACK_PLUS, "All ten, in two cups").min_size(vec2(200.0, 30.0))).clicked() {
                        models = (0..all).collect();
                    }
                });
                if let Some(title) = &copy {
                    head(ui, icon::COPY, "A copy");
                    twin = ui.add(egui::Button::new(format!("Copy {title}")).min_size(vec2(0.0, 30.0))).clicked();
                }
                back = Self::returning(ui, p, false);
            });
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| close = ui.button("Cancel").clicked());
        });
        close |= m.should_close();
        if let Some(id) = back {
            close = true;
            self.bring_back(id);
            self.go(id, ctx);
        } else if let Some(t) = road {
            close = true;
            if let Err(e) = self.new_road(t, ctx) {
                self.error = Some(e);
            }
        } else if !models.is_empty() {
            close = true;
            self.start_models(models, ctx);
        } else if twin {
            close = true;
            let p = self.project.as_mut().unwrap();
            let (level, title, base) = (p.docs[&current].now.level.clone(), p.title(current), p.base(current).unwrap());
            let obstacles = p.info(current).is_none_or(|e| e.obstacles);
            let name = p.new_name(&title, extra::NAME_MAX);
            if let Some(id) = p.add_track(&name, level, base, obstacles) {
                self.go(id, ctx);
            }
        }
        if close {
            self.ask = None;
        }
    }

    /// The same for the arenas
    pub(super) fn arena_dialog(&mut self, ctx: &egui::Context) {
        let current = self.current;
        let Some(p) = &mut self.project else { return };
        let kind = p.rom.kind;
        let free = p.free(true).len();
        let themes: Vec<u8> = (0..p.rom.tables.themes as u8).map(|n| 2 * n).filter(|&t| t != circuit::RAINBOW && gallery::base(&p.rom, t).is_some()).collect();
        let copy = (!p.is_race(current)).then(|| p.title(current));
        // The eleventh entry of the first page
        let island = kind.is_deluxe() && !p.docs.contains_key(&Id::Arena);
        let error = p.arena_error.clone();
        let (mut close, mut models, mut twin, mut first, mut back) = (false, vec![], false, false, None);
        let small = |t: &str| RichText::new(t).size(12.5).color(MUTED);
        let head = |ui: &mut egui::Ui, sign: &str, t: &str| {
            ui.add_space(8.0);
            ui.label(RichText::new(format!("{sign}  {t}")).font(look::bold(15.0)).color(Color32::WHITE));
        };
        let m = egui::Modal::new(egui::Id::new("add an arena")).frame(Frame::window(&ctx.style()).inner_margin(22)).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.label(RichText::new("Add an arena").font(look::title_font(22.0)).color(Color32::WHITE));
            ui.label(small(&format!("The arenas of the game stay as they are. {} {free} places left.", gallery::where_to_battle(kind))));
            ui.add_enabled_ui(free > 0, |ui| {
                head(ui, icon::SQUARE, "Empty ground");
                ui.label(small("Choose the scenery: you get a large closed square to draw on. Starts and rescues are in place."));
                ui.horizontal_wrapped(|ui| {
                    for &t in &themes {
                        if ui.add(egui::Button::new(super::backgrounds::name(t)).min_size(vec2(126.0, 30.0))).clicked() {
                            models = vec![battle::plain(t)];
                        }
                    }
                });
                head(ui, icon::SPARKLE, "Ready-made arenas");
                ui.label(small("Add them as they are, or change them afterwards."));
                let all = battle::ARENAS.len();
                ui.horizontal_wrapped(|ui| {
                    for m in &battle::ARENAS {
                        if ui.add(egui::Button::new(m.name).min_size(vec2(171.0, 30.0))).on_hover_text(theme::name(m.theme)).clicked() {
                            models = vec![m.clone()];
                        }
                    }
                    if ui.add_enabled(free >= all, look::primary(icon::STACK_PLUS, "All eight").min_size(vec2(171.0, 30.0))).clicked() {
                        models = battle::ARENAS.to_vec();
                    }
                });
                if let Some(title) = &copy {
                    head(ui, icon::COPY, "A copy");
                    twin = ui.add(egui::Button::new(format!("Copy {title}")).min_size(vec2(0.0, 30.0))).clicked();
                }
                back = Self::returning(ui, p, true);
            });
            if island {
                head(ui, icon::ISLAND, "On the first page of the game");
                ui.label(small("One arena only, at the end of the list. It shares the starts of Battle Map 2."));
                let b = ui.add_enabled(error.is_none(), egui::Button::new("KOOPA ISLAND").min_size(vec2(171.0, 30.0)));
                first = b.on_disabled_hover_text(error.as_deref().unwrap_or("")).clicked();
            }
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| close = ui.button("Cancel").clicked());
        });
        close |= m.should_close();
        if let Some(id) = back {
            close = true;
            self.bring_back(id);
            self.go(id, ctx);
        } else if !models.is_empty() {
            close = true;
            self.start_arenas(models, ctx);
        } else if first {
            close = true;
            p.docs.insert(Id::Arena, Doc::arena(Arena::koopa_island(), false));
            p.thumbs.remove(&Id::Arena);
            self.go(Id::Arena, ctx);
        } else if twin {
            close = true;
            match self.copy_arena() {
                Ok(id) => self.go(id, ctx),
                Err(e) => self.error = Some(e),
            }
        }
        if close {
            self.ask = None;
        }
    }

    fn copy_arena(&mut self) -> Result<Id, String> {
        let p = self.project.as_mut().ok_or("")?;
        let now = &p.docs[&self.current].now;
        let (mut level, mut gates) = (now.level.clone(), now.gates.clone());
        let base = p.base(self.current).unwrap_or(arena::TRACK);
        match self.current {
            Id::Track(n) => gates = extra::game_gates(&p.rom, n),
            Id::Arena => {
                // Its starts and its rescues are stored in another way.
                let [a, b] = p.arena_starts()[..] else { return Err("no starts".into()) };
                let starts = Starts::Battle([a, b].map(|s| (s.0 as i16, s.1 as i16)));
                let th = theme::load(&p.rom, level.theme, level.theme)?;
                level.route = Route { areas: battle::rescues(&level, &th).ok_or("No room to put the karts back.")?, starts, finish: None };
            }
            Id::Added(_) => {}
        }
        let name = p.title(self.current);
        p.add_arena(Extra { name, slot: 0, base, obstacles: false, level, gates }).ok_or_else(|| "All the places are taken.".into())
    }

    fn start_arenas(&mut self, list: Vec<battle::Model>, ctx: &egui::Context) {
        let Some(p) = &self.project else { return };
        let rom = p.rom.clone();
        self.start_job(if list.len() == 1 { "Drawing the arena..." } else { "Drawing the arenas..." }, ctx, move || {
            std::thread::scope(|s| {
                let work: Vec<_> = list.iter().map(|m| { let rom = &rom; (m.sky, s.spawn(move || battle::extra(rom, m, 0))) }).collect();
                let arenas = work.into_iter().map(|(sky, w)| Ok((w.join().map_err(|_| "This arena could not be drawn.")??, sky)));
                arenas.collect::<Result<Vec<_>, String>>().map(Done::Arenas)
            })
        });
    }

    pub(super) fn arenas_done(&mut self, list: Vec<(Extra, Option<usize>)>, ctx: &egui::Context) {
        let mut ids = vec![];
        for (mut e, sky) in list {
            let Some(p) = &mut self.project else { return };
            if let Some(sky) = sky.and_then(|s| gallery::sky(&p.rom, s).ok())
                && let Some(t) = p.add_sky(sky, false)
            {
                e.level.background = t;
            }
            ids.extend(p.add_arena(e));
        }
        if let Some(id) = ids.first() {
            self.go(*id, ctx);
            self.status = if ids.len() == 1 { "Arena added".into() } else { format!("{} arenas added", ids.len()) };
        }
    }

    /// Gates of Gate Rush, at most, in a set of the current arena
    pub(super) fn gates_max(&self) -> usize {
        if self.current == Id::Arena { arena::GATES_MAX } else { extra::GATES_MAX }
    }
    pub(super) fn gates_button(&mut self, ui: &mut egui::Ui) {
        let b = look::wide(ui, true, egui::Button::new(format!("{}  Place the gates", icon::SPARKLE)));
        if look::tip(b, "Place the gates", "", "Eleven gates in each set, spread over the ground as it is now. They replace those of the arena.").clicked() {
            self.automatic(|level, th| { let g = battle::gates(level, th); (g[0].len() >= battle::GATES_MIN).then_some(()).map(|()| Box::new(move |a: &mut Arena| a.gates = g) as Box<dyn FnOnce(&mut Arena)>) });
        }
    }
    pub(super) fn rescue_button(&mut self, ui: &mut egui::Ui) {
        let b = look::wide(ui, true, egui::Button::new(format!("{}  Place the rescues", icon::LIFEBUOY)));
        if look::tip(b, "Place the rescues", "", "A kart that falls comes back to the nearest piece of ground, as the arena is now. To be done again when the ground has changed.").clicked() {
            self.automatic(|level, th| battle::rescues(level, th).map(|r| Box::new(move |a: &mut Arena| a.level.route.areas = r) as Box<dyn FnOnce(&mut Arena)>));
        }
    }
    /// Change something found from the drawing of the current arena.
    fn automatic(&mut self, find: impl Fn(&Level, &Theme) -> Option<Box<dyn FnOnce(&mut Arena)>>) {
        let Some(p) = &self.project else { return };
        let level = &p.docs[&self.current].now.level;
        let found = theme::load(&p.rom, level.theme, level.theme).ok().and_then(|th| find(level, &th));
        self.picked = None;
        match found {
            Some(change) => self.edit(change),
            None => self.error = Some("There is not enough free ground in this arena.".into()),
        }
    }

    /// A track with a simple loop, whose road can be shaped.
    fn new_road(&mut self, t: u8, ctx: &egui::Context) -> Result<(), String> {
        let p = self.project.as_mut().ok_or("")?;
        let grounds = p.grounds(t);
        let (Some(&road), Some(&ground)) = (grounds.0.first(), grounds.1.first()) else { return Err("No road can be drawn with this scenery.".into()) };
        let base = gallery::base(&p.rom, t).ok_or("No race track of the game has this scenery.")?;
        let mut level = p.rom.track(base)?;
        level.background = t;
        // Plain ground until the road is drawn
        let th = theme::load(&p.rom, t, t)?;
        let les = Lessons::load(&p.rom, t, &th)?;
        level.items.clear();
        level.map = (0..SIZE * SIZE).map(|i| les.texture(ground, i % SIZE, i / SIZE).unwrap_or(0)).collect();
        let name = p.new_name("NEW TRACK", extra::NAME_MAX);
        let id = p.add_track(&name, level, base, false).ok_or("All the places are taken.")?;
        p.docs.get_mut(&id).unwrap().now.road = Some(Plan::simple(t, road, ground));
        self.go(id, ctx);
        self.set_tool(Tool::Road);
        self.start_road(ctx);
        Ok(())
    }

    fn start_models(&mut self, list: Vec<usize>, ctx: &egui::Context) {
        let Some(p) = &self.project else { return };
        let rom = p.rom.clone();
        self.start_job("Drawing the tracks...", ctx, move || {
            std::thread::scope(|s| {
                let work: Vec<_> = list.iter().map(|&k| { let rom = &rom; (k, s.spawn(move || gallery::draw(rom, &gallery::TRACKS[k]))) }).collect();
                let levels = work.into_iter().map(|(k, w)| Ok((k, w.join().map_err(|_| "This track could not be drawn.")??)));
                levels.collect::<Result<Vec<_>, String>>().map(Done::Models)
            })
        });
    }

    pub(super) fn models_done(&mut self, list: Vec<(usize, Level)>, ctx: &egui::Context) {
        let mut first = None;
        let count = list.len();
        for (k, mut level) in list {
            let Some(p) = &mut self.project else { return };
            let m = &gallery::TRACKS[k];
            if let Some(sky) = m.sky.and_then(|s| gallery::sky(&p.rom, s).ok())
                && let Some(t) = p.add_sky(sky, false)
            {
                level.background = t;
            }
            let Some(base) = gallery::base(&p.rom, m.theme) else { continue };
            let name = p.new_name(m.name, extra::NAME_MAX);
            let id = p.add_track(&name, level, base, false);
            first = first.or(id);
        }
        if let Some(id) = first {
            self.go(id, ctx);
            self.status = if count == 1 { "Track added".into() } else { format!("{count} tracks added") };
        }
    }

    /// Card of the right panel for an added track.
    pub(super) fn extra_options(&mut self, ui: &mut egui::Ui) {
        let id = self.current;
        let Some(p) = &mut self.project else { return };
        let Some(info) = p.info(id) else { return };
        let kind = p.rom.kind;
        let battle = p.is_added_arena(id);
        let small = |t: &str| RichText::new(t).size(12.0).color(MUTED);
        ui.label(small("Name in the menus"));
        let doc = p.docs.get_mut(&id).unwrap();
        let mut name = doc.now.name.clone();
        let r = ui.add(egui::TextEdit::singleline(&mut name).char_limit(extra::name_max(kind, battle)).font(look::title_font(17.0)).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 7)));
        if r.gained_focus() {
            doc.begin();
        }
        if r.changed() {
            doc.edit(|a| a.name = clean_name(&name));
        }
        if r.lost_focus() {
            doc.end();
        }
        let level = p.docs[&id].now.level.theme;
        let bases: Vec<(usize, String)> = (0..p.rom.tables.tracks).filter(|&n| !p.rom.is_battle(n) && p.rom.data[p.rom.tables.track_themes + n] == level).map(|n| (n, p.title(Id::Track(n)))).collect();
        let (mut base, mut obstacles) = (info.base, info.obstacles);
        if !battle {
            ui.label(small("Music and obstacles like"));
            egui::ComboBox::from_id_salt("base").width(ui.available_width()).selected_text(p.title(Id::Track(base))).show_ui(ui, |ui| {
                for (n, name) in &bases {
                    ui.selectable_value(&mut base, *n, name);
                }
            });
            ui.checkbox(&mut obstacles, "Keep its obstacles").on_hover_text("Pipes, moles, piranha plants, Thwomps... at the same places as on that track. Without them, only what you draw is there.");
        }
        let menu = p.menu(battle);
        let added_page = menu.place(id).is_some_and(|s| !menu.is_own(s));
        let new = Info { base, obstacles };
        if new != info {
            p.docs.get_mut(&id).unwrap().edit(|a| a.extra = Some(new));
        }
        if battle {
            if added_page {
                ui.label(small(gallery::where_to_battle(kind)));
            }
            self.rescue_button(ui);
            if kind.is_deluxe() {
                self.gates_button(ui);
            }
        } else {
            if added_page {
                ui.label(small(gallery::where_to_play(kind)));
            }
            ui.label(small("The game does not keep the best times of the added tracks."));
        }
        if ui.button(format!("{}  Delete this {}", icon::TRASH, if battle { "arena" } else { "track" })).clicked() {
            self.ask = Some(Ask::RemoveTrack(id));
        }
    }

    /// Place of the current track in the menus, and what can be done with it.
    pub(super) fn place_options(&mut self, ui: &mut egui::Ui) {
        let id = self.current;
        let Some(p) = &self.project else { return };
        let battle = !p.is_race(id);
        let menu = p.menu(battle);
        let small = |t: &str| RichText::new(t).size(12.0).color(MUTED);
        let Some(slot) = menu.place(id) else {
            ui.label(small("It is in no menu of the game."));
            if ui.add_enabled(!menu.free().is_empty(), egui::Button::new(format!("{}  Put it back in the menus", icon::ARROW_U_UP_LEFT))).clicked() {
                self.bring_back(id);
            }
            return;
        };
        ui.label(small("Place in the menus"));
        let mut new = slot;
        egui::ComboBox::from_id_salt("place").width(ui.available_width()).selected_text(p.place_name(battle, slot)).height(320.0).show_ui(ui, |ui| {
            let (first, all) = (extra::added_places(p.rom.kind, battle), extra::all_places(p.rom.kind, battle));
            // In the order of the pages
            for s in (first..all).chain(0..first).filter(|s| *s == slot || menu.can_move(id, *s)) {
                let taken = menu.get(s).filter(|_| s != slot).map_or(String::new(), |o| format!("  (exchange with {})", p.title(o)));
                ui.selectable_value(&mut new, s, format!("{}{taken}", p.place_name(battle, s)));
            }
        });
        ui.label(small("You can also drag it in the list."));
        if new != slot {
            self.do_move(id, new);
        } else if let (Id::Track(_), true) = (id, menu.can_remove(id)) {
            if ui.button(format!("{}  Take it out of the menus", icon::TRASH)).on_hover_text("Nothing is lost: it stays in the list of what can be added.").clicked() {
                self.take_out(id);
            }
        }
    }

    /// Type the name of the current track on its card, in the list.
    pub(super) fn start_rename(&mut self) {
        let id = self.current;
        let Some(p) = &self.project else { return };
        if let Id::Track(_) = id {
            self.status = "Only the tracks and arenas that you added can be renamed.".into();
            return;
        }
        self.battles = !p.is_race(id);
        self.search.clear();
        self.reveal = true;
        self.renaming = Some(Renaming { id, text: p.title(id), started: false });
    }

    pub(super) fn do_move(&mut self, id: Id, slot: usize) {
        let Some(p) = &mut self.project else { return };
        match p.move_track(id, slot) {
            Ok(done) => self.status = done,
            Err(why) if !why.is_empty() => self.status = why.into(),
            Err(_) => {}
        }
        self.reveal |= id == self.current;
    }
    /// A track of the game leaves the menus.
    pub(super) fn take_out(&mut self, id: Id) {
        let Some(p) = &mut self.project else { return };
        let battle = !p.is_race(id);
        p.menus[battle as usize].remove(id);
        self.status = format!("{} is out of the menus. To bring it back: {}", p.title(id), if battle { "Add an arena" } else { "Add a track" });
    }
    /// The opposite, at the first free place
    pub(super) fn bring_back(&mut self, id: Id) {
        let Some(p) = &mut self.project else { return };
        let battle = !p.is_race(id);
        if let Some(&slot) = p.free(battle).first() {
            p.wanted = None;
            p.menus[battle as usize].put(slot, id);
            self.status = format!("{} is back: {}", p.title(id), p.place_name(battle, slot));
            self.reveal |= id == self.current;
        }
    }
    /// Tracks of the game that can be brought back, in the dialogs that add one
    fn returning(ui: &mut egui::Ui, p: &Project, battle: bool) -> Option<Id> {
        let out = p.menu(battle).out();
        if out.is_empty() {
            return None;
        }
        ui.add_space(8.0);
        ui.label(RichText::new(format!("{}  Out of the menus", icon::ARROW_U_UP_LEFT)).font(look::bold(15.0)).color(Color32::WHITE));
        let mut chosen = None;
        egui::ScrollArea::vertical().max_height(110.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for id in out {
                    if ui.add(egui::Button::new(p.title(id)).min_size(vec2(126.0, 30.0))).clicked() {
                        chosen = Some(id);
                    }
                }
            });
        });
        chosen
    }

    pub(super) fn remove_track(&mut self, id: Id, ctx: &egui::Context) {
        let Some(p) = &self.project else { return };
        let battle = p.is_added_arena(id);
        let next = p.added().into_iter().find(|i| *i != id && p.is_added_arena(*i) == battle).unwrap_or(p.first(battle));
        if self.current == id {
            self.go(next, ctx);
        }
        if let Some(p) = &mut self.project {
            let back = p.menus[battle as usize].remove(id);
            self.status = format!("{} deleted{}", p.title(id), back.map_or(String::new(), |b| format!(": {} takes its place", p.title(b))));
            p.docs.remove(&id);
            p.thumbs.remove(&id);
        }
        // What was being computed for it is lost.
        if self.job.as_ref().is_some_and(|j| j.id == id) {
            self.job = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Moves and removals, as they come back from the ROM that is built
    #[test]
    fn moves_are_exported() {
        let Ok(dir) = std::env::var("SMK_ROMS") else { return };
        for name in ["us", "eu", "dx_us", "dx_eu"] {
            let path = PathBuf::from(format!("{dir}/{name}.sfc"));
            if !path.exists() { continue; }
            let mut p = Project::open(&path).unwrap();
            let kind = p.rom.kind;
            let (first, arenas) = (extra::added_places(kind, false), extra::added_places(kind, true));
            assert!(!p.is_modified());
            let (own, fields) = (extra::own(kind, false), extra::own(kind, true));
            let new = |p: &mut Project, name: &str| p.add_track(name, p.rom.track(own[0]).unwrap(), own[0], true).unwrap();
            let (a, b) = (new(&mut p, "ONE"), new(&mut p, "TWO"));
            assert!(p.move_track(Id::Track(own[4]), 9).is_err());
            p.move_track(a, first + 3).unwrap();
            p.move_track(b, 7).unwrap();
            p.move_track(Id::Track(own[0]), first + 1).unwrap();
            p.move_track(Id::Track(fields[0]), arenas + 3).unwrap();
            // Out of the additional page, where the exchange put it
            assert_eq!(p.menu(false).place(Id::Track(own[3])), Some(0));
            p.menus[0].remove(Id::Track(own[3]));
            assert!(p.is_modified());
            let places = |p: &Project, id: Id| p.title(id);
            let list = |p: &Project| -> Vec<Vec<(usize, String)>> { p.menus.iter().map(|m| m.entries().map(|(s, id)| (s, places(p, id))).collect()).collect() };
            let before = list(&p);
            let rom = Rom::parse(p.build(None).unwrap()).unwrap();
            let out = std::env::temp_dir().join(format!("smk_moves_{}_{name}.sfc", std::process::id()));
            std::fs::write(&out, &rom.original).unwrap();
            let mut q = Project::open(&out);
            std::fs::remove_file(&out).unwrap();
            let q = q.as_mut().unwrap();
            assert_eq!(list(q), before, "{name}");
            assert!(!q.is_modified());
            assert_eq!(q.menu(false).out(), [Id::Track(own[3])]);
            // To test a track, the others do not matter.
            let one = Rom::parse(q.build(Some((Id::Added(0), 0))).unwrap()).unwrap();
            assert!(one.moved.is_empty() && one.extras.len() == 1);
            // All back
            let deleted: Vec<Id> = q.added();
            for id in deleted {
                q.menus[0].remove(id);
                q.docs.remove(&id);
            }
            q.move_track(Id::Track(own[0]), first).unwrap();
            q.move_track(Id::Track(fields[0]), arenas).unwrap();
            assert!(!q.menu(false).is_changed() && !q.menu(true).is_changed(), "{name}");
            let clean = Rom::parse(q.build(None).unwrap()).unwrap();
            assert!(clean.moved.is_empty() && clean.extras.is_empty());
        }
    }
}
