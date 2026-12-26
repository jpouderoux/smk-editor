//! Tracks added to the game: their list, the dialog that makes them, their name and place in the menus.
use super::*;
use smk_core::circuit::{self, Plan};
use smk_core::extra::{self, Extra, Info};
use smk_core::{background, gallery};
use std::rc::Rc;

/// Kinds of ground for the road, and around it
pub(super) type Grounds = Rc<(Vec<u8>, Vec<u8>)>;

impl Project {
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
        out.sort_by_key(|i| self.info(*i).map(|e| e.slot));
        out
    }
    pub(super) fn info(&self, id: Id) -> Option<Info> {
        self.docs.get(&id)?.now.extra
    }
    pub(super) fn free_places(&self) -> Vec<usize> {
        let used: Vec<usize> = self.added().into_iter().filter_map(|i| self.info(i)).map(|e| e.slot).collect();
        (0..extra::places(self.rom.kind)).filter(|s| !used.contains(s)).collect()
    }
    /// Put a track in the first free place; its number, or `None` if the menus are full.
    pub(super) fn add_track(&mut self, name: &str, level: Level, base: usize, obstacles: bool) -> Option<Id> {
        let slot = *self.free_places().first()?;
        let id = Id::Added(self.next_added);
        self.next_added += 1;
        self.docs.insert(id, Doc::added(Extra { name: name.into(), slot, base, obstacles, level }, false));
        Some(id)
    }
    /// A name that no added track has
    fn new_name(&self, start: &str) -> String {
        let start = clean_name(start);
        let start = start.trim();
        let taken = |n: &str| self.added().iter().any(|i| self.docs[i].now.name == n);
        if !taken(start) {
            return start.into();
        }
        let start = start[..start.len().min(extra::NAME_MAX - 3)].trim_end();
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
        let (mut close, mut road, mut models, mut twin) = (false, None, vec![], false);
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
            });
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| close = ui.button("Cancel").clicked());
        });
        close |= m.should_close();
        if let Some(t) = road {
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
            let name = p.new_name(&title);
            if let Some(id) = p.add_track(&name, level, base, obstacles) {
                self.go(id, ctx);
            }
        }
        if close {
            self.ask = None;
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
        let name = p.new_name("NEW TRACK");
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
            let name = p.new_name(m.name);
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
        let small = |t: &str| RichText::new(t).size(12.0).color(MUTED);
        ui.label(small("Name in the menus"));
        let doc = p.docs.get_mut(&id).unwrap();
        let mut name = doc.now.name.clone();
        let r = ui.add(egui::TextEdit::singleline(&mut name).font(look::title_font(17.0)).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 7)));
        if r.gained_focus() {
            doc.begin();
        }
        if r.changed() {
            doc.edit(|a| a.name = clean_name(&name));
        }
        if r.lost_focus() {
            doc.end();
        }
        ui.label(small("Place in the added cups"));
        let others: Vec<(usize, Id)> = p.added().into_iter().filter(|i| *i != id).filter_map(|i| Some((p.info(i)?.slot, i))).collect();
        let mut slot = info.slot;
        egui::ComboBox::from_id_salt("place").width(ui.available_width()).selected_text(extra::place_name(slot)).height(320.0).show_ui(ui, |ui| {
            for s in 0..extra::places(kind) {
                let taken = others.iter().find(|o| o.0 == s).map_or(String::new(), |o| format!("  (swap with {})", p.docs[&o.1].now.name));
                ui.selectable_value(&mut slot, s, format!("{}{taken}", extra::place_name(s)));
            }
        });
        let level = p.docs[&id].now.level.theme;
        let bases: Vec<(usize, String)> = (0..p.rom.tables.tracks).filter(|&n| !p.rom.is_battle(n) && p.rom.data[p.rom.tables.track_themes + n] == level).map(|n| (n, p.title(Id::Track(n)))).collect();
        let (mut base, mut obstacles) = (info.base, info.obstacles);
        ui.label(small("Music and obstacles like"));
        egui::ComboBox::from_id_salt("base").width(ui.available_width()).selected_text(p.title(Id::Track(base))).show_ui(ui, |ui| {
            for (n, name) in &bases {
                ui.selectable_value(&mut base, *n, name);
            }
        });
        ui.checkbox(&mut obstacles, "Keep its obstacles").on_hover_text("Pipes, moles, piranha plants, Thwomps... at the same places as on that track. Without them, only what you draw is there.");
        let new = Info { slot, base, obstacles };
        if new != info {
            if let Some((_, other)) = others.iter().find(|o| o.0 == slot) {
                p.docs.get_mut(other).unwrap().edit(|a| if let Some(e) = &mut a.extra { e.slot = info.slot });
            }
            p.docs.get_mut(&id).unwrap().edit(|a| a.extra = Some(new));
        }
        ui.label(small(gallery::where_to_play(kind)));
        ui.label(small("The game does not keep the best times of the added tracks."));
        if ui.button(format!("{}  Delete this track", icon::TRASH)).clicked() {
            self.ask = Some(Ask::RemoveTrack(id));
        }
    }

    pub(super) fn remove_track(&mut self, id: Id, ctx: &egui::Context) {
        let Some(p) = &self.project else { return };
        let next = p.added().into_iter().find(|i| *i != id).unwrap_or(Id::Track(p.tracks[0].1[0].0));
        if self.current == id {
            self.go(next, ctx);
        }
        if let Some(p) = &mut self.project {
            p.docs.remove(&id);
            p.thumbs.remove(&id);
        }
        // What was being computed for it is lost.
        if self.job.as_ref().is_some_and(|j| j.id == id) {
            self.job = None;
        }
    }
}
