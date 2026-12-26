//! Ready-made objects: oil, puddles, bumps, holes, walls... laid in one click.
use super::*;
use smk_core::elements::{self, Effect, Element, Kit};
use std::rc::Rc;

impl Project {
    pub(super) fn kit(&mut self, theme: u8) -> Rc<Kit> {
        self.kits.entry(theme).or_insert_with(|| Rc::new(elements::load(&self.rom, theme).unwrap_or_default())).clone()
    }
}

/// The element on its ground, one tile around it, or alone.
fn draw(g: &egui::Painter, sheet: egui::TextureId, e: &Element, first: Pos2, size: f32, ground: bool, tint: Color32) {
    let cell = |x: usize, y: usize, t: u8| {
        let r = Rect::from_min_size(first + vec2(x as f32, y as f32) * size, Vec2::splat(size));
        g.image(sheet, r, tile_uv(t), tint);
    };
    let edge = ground as usize;
    for y in 0..e.h + 2 * edge {
        for x in 0..e.w + 2 * edge {
            let inside = (edge..e.w + edge).contains(&x) && (edge..e.h + edge).contains(&y);
            let own = if inside { e.cells[(y - edge) * e.w + x - edge] } else { None };
            if let Some(t) = own.or(e.ground.filter(|_| ground)) {
                cell(x, y, t);
            }
        }
    }
}

impl App {
    /// The object to lay: the one chosen, or the first of the theme.
    pub(super) fn object(&mut self) -> Option<Element> {
        let p = self.project.as_mut()?;
        let kit = p.kit(p.docs[&self.current].now.level.theme);
        self.object.clone().filter(|o| kit.elements.contains(o)).or_else(|| kit.elements.first().cloned())
    }

    /// Battles always have their items: only races are run in time trial.
    fn on_a_race(&self) -> bool {
        self.project.as_ref().is_some_and(|p| matches!(self.current, Id::Track(n) if !p.rom.is_battle(n)))
    }

    pub(super) fn object_options(&mut self, ui: &mut egui::Ui) {
        let (chosen, race) = (self.object(), self.on_a_race());
        let Some(p) = &mut self.project else { return };
        let level = &p.docs[&self.current].now.level;
        let (theme, sky, items) = (level.theme, level.background, level.items.len());
        let kit = p.kit(theme);
        let skin = &p.skins[&(theme, sky)];
        let small = |t: String| RichText::new(t).size(12.0).color(MUTED);
        ui.label(small("Click on the map to lay the object. Right click on an object of the map to remove it.".into()));
        if race && chosen.as_ref().is_some_and(Element::can_be_drawn) {
            let help = "In time trial, the game leaves out the items: oil, zippers, jump bars, panels and coins. Drawn in the map, this object is there in every mode, and does not count among the items.";
            ui.checkbox(&mut self.draw_items, "Also in time trial (drawn in the map)").on_hover_text(help);
        }
        for (effect, title, what) in Effect::ALL {
            let list: Vec<_> = kit.elements.iter().filter(|e| e.effect == effect).collect();
            if list.is_empty() {
                continue;
            }
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).font(look::bold(14.0)).color(Color32::WHITE));
                ui.label(small(what.into()));
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                for e in list {
                    let (rect, r) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::click());
                    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, chosen.as_ref() == Some(e), title));
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let on = chosen.as_ref() == Some(e);
                    ui.painter().rect_filled(rect, 9.0, if r.hovered() { Color32::from_rgb(74, 84, 122) } else { RAISED });
                    let edge = if e.ground.is_some() { 2 } else { 0 };
                    let (w, h) = ((e.w + edge) as f32, (e.h + edge) as f32);
                    let s = (44.0 / w.max(h)).min(17.0);
                    let first = rect.center() - vec2(w, h) * s / 2.0;
                    draw(ui.painter(), skin.sheet.id(), e, first, s, edge > 0, Color32::WHITE);
                    ui.painter().rect_stroke(rect, 9.0, outline(on), StrokeKind::Inside);
                    let kind = if e.item.is_some() { "item, laid over the ground" } else { "drawn in the map" };
                    if r.on_hover_text(format!("{} x {} tiles, {kind}", e.w, e.h)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.object = Some(e.clone());
                    }
                }
            });
        }
        ui.add_space(2.0);
        ui.label(small(format!("Items on this track: {items} of {}. Oil, zippers, jump bars, panels and coins are items.", level::MAX_ITEMS)));
    }

    pub(super) fn lay_object(&mut self, t: (i32, i32)) {
        let sym = self.symmetry;
        let Some(mut e) = self.object() else { return };
        if self.draw_items && self.on_a_race() {
            e = e.drawn();
        }
        let Some(d) = self.doc() else { return };
        if e.item.is_some() && d.now.level.items.len() >= level::MAX_ITEMS {
            self.status = format!("No more than {} items.", level::MAX_ITEMS);
            return;
        }
        let (x, y) = e.corner(t.0, t.1);
        let fits = e.ground.is_none_or(|g| ground_fits(&d.now.level, &e, g, x, y));
        d.add_element(&e, x, y, sym);
        if !fits {
            self.status = "This object was drawn for another ground: its edges may show.".into();
        }
    }

    pub(super) fn remove_object(&mut self, t: (i32, i32)) {
        if let Some(n) = self.item_under(t) {
            self.edit(|a| {
                a.level.items.remove(n);
            });
            return;
        }
        let sym = self.symmetry;
        let Some(p) = &mut self.project else { return };
        let kit = p.kit(p.docs[&self.current].now.level.theme);
        if !p.docs.get_mut(&self.current).unwrap().remove_element(t.0, t.1, &kit.plain, sym) {
            self.status = "No separate object here: it touches something else, or it is the ground.".into();
        }
    }

    /// The object under the pointer, before the click.
    pub(super) fn paint_object(&self, g: &egui::Painter, t: (i32, i32), at: &dyn Fn(f32, f32) -> Pos2) {
        let Some(p) = &self.project else { return };
        let level = &p.docs[&self.current].now.level;
        let Some(kit) = p.kits.get(&level.theme) else { return };
        let Some(e) = self.object.as_ref().filter(|o| kit.elements.contains(o)).or(kit.elements.first()) else { return };
        let (x, y) = e.corner(t.0, t.1);
        let fits = e.ground.is_none_or(|n| ground_fits(level, e, n, x, y));
        let sheet = p.skins[&(level.theme, level.background)].sheet.id();
        for (x, y) in self.symmetry.images(x, y, e.w as i32, e.h as i32) {
            let first = at(x as f32, y as f32);
            draw(g, sheet, e, first, self.zoom, false, Color32::from_white_alpha(200));
            let r = Rect::from_min_size(first, vec2(e.w as f32, e.h as f32) * self.zoom);
            g.rect_stroke(r, 0.0, Stroke::new(3.0, Color32::BLACK), StrokeKind::Outside);
            g.rect_stroke(r, 0.0, Stroke::new(1.5, if fits { ACCENT } else { BAD }), StrokeKind::Outside);
        }
    }
}

/// Whether most of what is around the object is the ground it was drawn for.
fn ground_fits(level: &level::Level, e: &Element, ground: u8, x: i32, y: i32) -> bool {
    let (w, h) = (e.w as i32, e.h as i32);
    let around = (-1..=w).flat_map(|i| [(i, -1), (i, h)]).chain((0..h).flat_map(|j| [(-1, j), (w, j)]));
    let tiles: Vec<_> = around.filter_map(|(i, j)| level.tile(x + i, y + j)).collect();
    tiles.iter().filter(|&&t| t == ground).count() * 2 > tiles.len()
}
