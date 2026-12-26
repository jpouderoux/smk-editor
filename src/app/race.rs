//! Path of the computer karts, starts and finish line, on the map.
use super::*;
use smk_core::route::{Area, Finish, MAX_AREAS, Route, Shape, Starts};

/// Measured in the game: about 1.5, 2, 2.4 and more than 2.5 pixels per frame in 50cc.
const SPEEDS: [(&str, &str, Color32); 4] = [
    ("Slow", "Tight bend", Color32::from_rgb(255, 92, 92)),
    ("Medium", "Bend", Color32::from_rgb(255, 176, 60)),
    ("Fast", "Wide bend", Color32::from_rgb(190, 226, 70)),
    ("Flat out", "Straight", Color32::from_rgb(70, 214, 235)),
];
const START: Color32 = Color32::from_rgb(150, 230, 150);

/// What is being moved, as it was when the button was pressed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Grab {
    /// New area, from this tile
    New((i32, i32)),
    /// Dot of an area, and the pointer's distance to it
    Target(usize, Vec2),
    /// Corner of an area: on the right, at the bottom, and the pointer's distance to it
    Corner(usize, bool, bool, Vec2),
    Area(usize, Area, Vec2),
    Grid(Starts, Option<Finish>, Vec2),
    /// Second column of the grid
    Second(i16, Vec2),
    Player(usize, (i16, i16), Vec2),
    Line(Finish, Vec2),
    /// End of the line: on the right, and the pointer's distance to it
    End(bool, Vec2),
}

fn cell(v: f32) -> i32 {
    ((v / 2.0).floor() as i32).clamp(0, 63)
}

/// The line and its zone, moved by some pixels.
fn moved(f: Finish, d: Vec2) -> Finish {
    let line = (f.line as i32 + d.y as i32).clamp(0, 1016);
    let y = line / 16 - (f.line as i32 / 16 - f.y as i32);
    let x = f.x as i32 + (d.x / 16.0).round() as i32;
    Finish { line: line as u16, x: x.clamp(0, 64 - f.w as i32) as u8, y: y.clamp(0, 64 - f.h as i32) as u8, ..f }
}

impl Project {
    /// Route of a track of the game before any change
    fn original(&self, id: Id) -> Option<Route> {
        let Id::Track(n) = id else { return None };
        self.rom.track(n).ok().map(|l| l.route)
    }
}

impl App {
    fn grip(&self) -> f32 {
        (9.0 / self.zoom).max(1.0)
    }
    fn target_under(&self, f: Vec2) -> Option<usize> {
        let areas = &self.project.as_ref()?.docs[&self.current].now.level.route.areas;
        let far = |a: &Area| (vec2(a.target.0 as f32, a.target.1 as f32) - f).length();
        if let Some(n) = self.picked.filter(|&n| areas.get(n).is_some_and(|a| far(a) < self.grip())) {
            return Some(n);
        }
        let best = areas.iter().enumerate().min_by(|a, b| far(a.1).total_cmp(&far(b.1)))?;
        (far(best.1) < self.grip()).then_some(best.0)
    }
    fn area_under(&self, f: Vec2) -> Option<usize> {
        self.project.as_ref()?.docs[&self.current].now.level.route.area_at(((f.x * 8.0) as i32, (f.y * 8.0) as i32))
    }

    pub(super) fn press_route(&mut self, t: (i32, i32), f: Vec2, shift: bool) -> Option<Grab> {
        let r = self.project.as_ref()?.docs[&self.current].now.level.route.clone();
        let near = |x: f32, y: f32| (vec2(x, y) - f).length() < self.grip();
        if self.tool == Tool::Path {
            if shift {
                return Some(Grab::New(t));
            }
            let picked = self.picked.and_then(|n| Some((n, *r.areas.get(n)?)));
            if let Some((n, a)) = picked {
                let (x, y, w, h) = (2.0 * a.x as f32, 2.0 * a.y as f32, 2.0 * a.w as f32, 2.0 * a.h as f32);
                let on_target = near(a.target.0 as f32, a.target.1 as f32);
                for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
                    let (x, y) = (if right { x + w } else { x }, if bottom { y + h } else { y });
                    if !on_target && near(x, y) {
                        return Some(Grab::Corner(n, right, bottom, f - vec2(x, y)));
                    }
                }
            }
            if let Some(n) = self.target_under(f) {
                self.picked = Some(n);
                let (x, y) = r.areas[n].target;
                return Some(Grab::Target(n, f - vec2(x as f32, y as f32)));
            }
            // The selected area first, if another one covers it.
            let inside = picked.filter(|(_, a)| a.contains(cell(f.x), cell(f.y))).map(|p| p.0);
            if let Some(n) = inside.or(self.area_under(f)) {
                self.picked = Some(n);
                return Some(Grab::Area(n, r.areas[n], f));
            }
            return Some(Grab::New(t));
        }
        let kart = r.starts.karts().iter().position(|k| (vec2(k.0 as f32, k.1 as f32) / 8.0 - f).length() < self.grip().max(1.4));
        if let Some(k) = r.finish {
            let (y, x) = (k.line as f32 / 8.0, 2.0 * k.x as f32);
            for (right, x) in [(false, x), (true, x + 2.0 * k.w as f32)] {
                if near(x, y) {
                    return Some(Grab::End(right, f - vec2(x, y)));
                }
            }
            if kart.is_none() && (f.y - y).abs() < self.grip() && (x..x + 2.0 * k.w as f32).contains(&f.x) {
                return Some(Grab::Line(k, f));
            }
        }
        match r.starts {
            Starts::Battle(p) => kart.map(|n| Grab::Player(n, p[n], f)),
            Starts::Race { side, .. } if kart? % 2 == 1 => Some(Grab::Second(side, f)),
            s => Some(Grab::Grid(s, r.finish, f)),
        }
    }

    pub(super) fn drag_route(&mut self, grab: Grab, f: Vec2) {
        let follow = self.line_follows;
        let Some(d) = self.doc() else { return };
        let mut r = d.now.level.route.clone();
        let tile = |v: f32| v.round().clamp(0.0, 127.0) as u8;
        // Half tiles, in pixels
        let half = |old: i16, by: f32| (old + (by * 2.0).round() as i16 * 4).clamp(0, 1020);
        // Whole tiles, in pixels
        let step = |from: Vec2| ((f - from).round()) * 8.0;
        match grab {
            Grab::New(_) => return,
            Grab::Target(n, off) => r.areas[n].target = (tile(f.x - off.x), tile(f.y - off.y)),
            Grab::Corner(n, right, bottom, off) => {
                let f = f - off;
                let a = &mut r.areas[n];
                let (x0, y0) = (a.x as i32, a.y as i32);
                let (x1, y1) = (x0 + a.w as i32 - 1, y0 + a.h as i32 - 1);
                // The corner is between two cells: the pointer rounds to the nearest.
                let edge = |v: f32, end: bool| (v / 2.0).round() as i32 - end as i32;
                let (cx, cy) = (edge(f.x, right).clamp(0, 63), edge(f.y, bottom).clamp(0, 63));
                let mut w = if right { cx - x0 } else { x1 - cx }.max(0) + 1;
                let mut h = if bottom { cy - y0 } else { y1 - cy }.max(0) + 1;
                if a.shape != Shape::Rectangle {
                    let room = |end: bool, low: i32, high: i32| if end { 64 - low } else { high + 1 };
                    w = w.max(h).min(room(right, x0, x1)).min(room(bottom, y0, y1));
                    h = w;
                }
                (a.w, a.h) = (w as u8, h as u8);
                a.x = if right { x0 } else { x1 + 1 - w } as u8;
                a.y = if bottom { y0 } else { y1 + 1 - h } as u8;
            }
            Grab::Area(n, old, from) => {
                let by = ((f - from) / 2.0).round();
                let x = (old.x as i32 + by.x as i32).clamp(0, 64 - old.w as i32);
                let y = (old.y as i32 + by.y as i32).clamp(0, 64 - old.h as i32);
                let shift = |v: u8, new: i32, old: u8| (v as i32 + 2 * (new - old as i32)).clamp(0, 127) as u8;
                r.areas[n] = Area { x: x as u8, y: y as u8, target: (shift(old.target.0, x, old.x), shift(old.target.1, y, old.y)), ..old };
            }
            Grab::Grid(old, finish, from) => {
                if let Starts::Race { x, y, side } = old {
                    let by = step(from);
                    let by = vec2(by.x.clamp(-(x.min(x + side) as f32), 1016.0 - x.max(x + side) as f32), by.y.clamp(16.0 - y as f32, 848.0 - y as f32));
                    r.starts = Starts::Race { x: x + by.x as i16, y: y + by.y as i16, side };
                    if follow {
                        r.finish = finish.map(|k| moved(k, by));
                    }
                }
            }
            Grab::Second(old, from) => {
                if let Starts::Race { x, side, .. } = &mut r.starts {
                    *side = half(*x + old, f.x - from.x) - *x;
                }
            }
            Grab::Player(n, old, from) => {
                if let Starts::Battle(p) = &mut r.starts {
                    p[n] = (half(old.0, f.x - from.x), half(old.1, f.y - from.y));
                }
            }
            Grab::Line(old, from) => r.finish = Some(moved(old, step(from))),
            Grab::End(right, off) => {
                if let Some(k) = &mut r.finish {
                    let edge = ((f.x - off.x) / 2.0).round() as i32;
                    let (x0, x1) = (k.x as i32, k.x as i32 + k.w as i32);
                    let (x0, x1) = if right { (x0, edge.clamp(x0 + 1, 64)) } else { (edge.clamp(0, x1 - 1), x1) };
                    (k.x, k.w) = (x0 as u8, (x1 - x0) as u8);
                }
            }
        }
        if r != d.now.level.route {
            d.edit(|a| a.level.route = r);
        }
    }

    pub(super) fn release_route(&mut self, grab: Grab, t: (i32, i32)) {
        let Grab::New(from) = grab else { return };
        if from == t {
            self.picked = None;
            return;
        }
        let (x0, y0, x1, y1) = span(from, t);
        let (x, y) = (x0 / 2, y0 / 2);
        let (w, h) = (x1 / 2 - x + 1, y1 / 2 - y + 1);
        let middle = (2 * x + w, 2 * y + h);
        let picked = self.picked;
        let Some(d) = self.doc() else { return };
        let areas = &d.now.level.route.areas;
        if areas.len() >= MAX_AREAS {
            self.status = format!("No more than {MAX_AREAS} areas.");
            return;
        }
        // After the selected area, or after the one that leads here
        let far = |a: &Area| (a.target.0 as i32 - middle.0).pow(2) + (a.target.1 as i32 - middle.1).pow(2);
        let before = picked.filter(|&n| n < areas.len()).or_else(|| (0..areas.len()).min_by_key(|&n| far(&areas[n])));
        let at = before.map_or(0, |n| n + 1);
        let speed = before.map_or(1, |n| areas[n].speed);
        let target = (middle.0.min(127) as u8, middle.1.min(127) as u8);
        let new = Area { shape: Shape::Rectangle, x: x as u8, y: y as u8, w: w as u8, h: h as u8, target, speed, crossing: false };
        d.edit(|a| a.level.route.areas.insert(at, new));
        self.picked = Some(at);
        self.status = format!("Area {} added", at + 1);
    }

    pub(super) fn delete_area(&mut self, f: Vec2) {
        if let Some(n) = self.target_under(f).or(self.area_under(f)) {
            self.delete_picked(n);
        }
    }

    // ---- right panel

    pub(super) fn path_options(&mut self, ui: &mut egui::Ui) {
        let picked = self.picked;
        let Some(p) = &mut self.project else { return };
        let battle = !p.is_race(self.current);
        let original = p.original(self.current).map(|r| r.areas);
        let own = p.is_added_arena(self.current);
        let doc = p.docs.get_mut(&self.current).unwrap();
        let count = doc.now.level.route.areas.len();
        gauge(ui, count, MAX_AREAS);
        let small = |t: &str| RichText::new(t).size(12.0).color(MUTED);
        if own {
            self.rescue_button(ui);
        }
        let doc = self.project.as_mut().unwrap().docs.get_mut(&self.current).unwrap();
        if !battle && !doc.now.level.route.is_aligned() {
            let b = look::wide(ui, true, look::primary(icon::FLAG_CHECKERED, "Number from the start"));
            let help = "The first kart must stand in the last area: laps are counted from there. The areas keep their order.";
            if look::tip(b, "Number from the start", "", help).clicked() {
                doc.edit(|a| a.level.route.align());
                self.picked = None;
            }
        }
        let Some((n, a)) = picked.and_then(|n| Some((n, *doc.now.level.route.areas.get(n)?))) else {
            ui.label(small(if battle {
                "Nobody follows this path in a battle: its areas only tell Lakitu where to put a kart back."
            } else {
                "In each numbered area, the computer karts head for the dot, at the speed of the area. Laps and Lakitu's rescues use the same areas."
            }));
            ui.label(small("Click an area to select it, drag it to move it, drag its dot or its corners.\nDrag outside the areas, or with Shift anywhere: new area.\nRight click: delete."));
            for (name, what, color) in SPEEDS.into_iter().filter(|_| !battle) {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    ui.painter().rect_filled(r, 4.0, color);
                    ui.label(RichText::new(name).size(13.0));
                    ui.label(small(what));
                });
            }
            if original.as_ref().is_some_and(|o| *o != doc.now.level.route.areas) {
                let b = look::wide(ui, true, egui::Button::new(format!("{}  Back to the path of the ROM", icon::ARROW_COUNTER_CLOCKWISE)));
                if b.clicked() {
                    doc.edit(|a| a.level.route.areas = original.unwrap());
                }
            }
            return;
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Area {} of {count}", n + 1)).font(look::bold(15.0)).color(Color32::WHITE));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if look::icon_button(ui, icon::CARET_RIGHT, "Next area", false, true, 28.0).on_hover_text("Next area").clicked() {
                    self.picked = Some((n + 1) % count);
                }
                if look::icon_button(ui, icon::CARET_LEFT, "Previous area", false, true, 28.0).on_hover_text("Previous area").clicked() {
                    self.picked = Some((n + count - 1) % count);
                }
            });
        });
        let mut new = a;
        if !battle {
            ui.label(small("Speed"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for (k, (name, what, color)) in SPEEDS.into_iter().enumerate() {
                    let on = a.speed == k as u8;
                    let text = RichText::new(name).size(12.5).color(if on { Color32::BLACK } else { color });
                    let b = egui::Button::new(text).fill(if on { color } else { RAISED }).min_size(vec2(67.0, 28.0));
                    if ui.add(b).on_hover_text(what).clicked() {
                        new.speed = k as u8;
                    }
                }
            });
        }
        ui.label(small("Shape"));
        ui.horizontal(|ui| {
            for (shape, name) in Shape::ALL {
                let on = a.shape == shape;
                let b = look::icon_button(ui, "", name, on, true, 38.0);
                let r = b.rect.shrink(11.0);
                ui.painter().add(egui::Shape::convex_polygon(corners(shape, r), if on { ON_ACCENT } else { TEXT }, Stroke::NONE));
                if b.on_hover_text(name).clicked() {
                    new.shape = shape;
                    if shape != Shape::Rectangle {
                        // Triangles are as wide as they are high.
                        new.w = a.w.max(a.h).min(64 - a.x).min(64 - a.y);
                        new.h = new.w;
                    }
                }
            }
        });
        if !battle {
            ui.checkbox(&mut new.crossing, "The track crosses itself here").on_hover_text("Set by the game on the areas of a crossroads.");
        }
        if new != a {
            doc.edit(|d| d.level.route.areas[n] = new);
        }
        let (mut split, mut swap, mut delete) = (false, None, false);
        ui.horizontal(|ui| {
            let b = ui.add_enabled(a.shape == Shape::Rectangle && a.w.max(a.h) > 1 && count < MAX_AREAS, egui::Button::new(format!("{}  Split", icon::SCISSORS)));
            split = b.on_hover_text("Two areas instead of one, to add a dot in the middle").clicked();
            delete = ui.button(format!("{}  Delete", icon::TRASH)).clicked();
            if look::icon_button(ui, icon::ARROW_LEFT, "Earlier on the path", false, n > 0, 28.0).on_hover_text("Earlier on the path").clicked() {
                swap = Some(n - 1);
            }
            if look::icon_button(ui, icon::ARROW_RIGHT, "Later on the path", false, n + 1 < count, 28.0).on_hover_text("Later on the path").clicked() {
                swap = Some(n + 1);
            }
        });
        if split {
            let (mut one, mut two) = (a, a);
            // The second half is the one on the side of the target.
            let wide = a.w > a.h;
            let (at, size, target) = if wide { (a.x, a.w, a.target.0) } else { (a.y, a.h, a.target.1) };
            let (low, high) = ((at, size / 2), (at + size / 2, size - size / 2));
            let (first, last) = if target as u32 >= 2 * at as u32 + size as u32 { (low, high) } else { (high, low) };
            let middle = |v: (u8, u8)| (2 * v.0 as u32 + v.1 as u32).min(127) as u8;
            if wide {
                (one.x, one.w, two.x, two.w) = (first.0, first.1, last.0, last.1);
            } else {
                (one.y, one.h, two.y, two.h) = (first.0, first.1, last.0, last.1);
            }
            one.target = (middle((two.x, two.w)), middle((two.y, two.h)));
            doc.edit(|d| {
                d.level.route.areas[n] = one;
                d.level.route.areas.insert(n + 1, two);
            });
        }
        if let Some(m) = swap {
            doc.edit(|d| d.level.route.areas.swap(n, m));
            self.picked = Some(m);
        }
        if delete {
            self.delete_picked(n);
        }
    }

    pub(super) fn start_options(&mut self, ui: &mut egui::Ui) {
        let Some(p) = &mut self.project else { return };
        let battle = !p.is_race(self.current);
        let original = p.original(self.current);
        let doc = p.docs.get_mut(&self.current).unwrap();
        let small = |t: &str| RichText::new(t).size(12.0).color(MUTED);
        if battle {
            ui.label(small("Drag P1 and P2. P1 faces up, P2 faces down."));
            if self.current == Id::Track(arena::TRACK) && p.rom.kind.is_deluxe() {
                ui.label(small("The additional arena starts at the same places."));
            }
        } else {
            ui.label(small("Drag kart 1 (or 3, 5, 7) to move the grid, kart 2 to move the second column. The karts always face up."));
            ui.checkbox(&mut self.line_follows, "The finish line follows the grid");
            ui.label(small("The finish line can also be moved alone, and its ends show where a lap is counted: it must cross the whole road.\n\nThe chequered line on the ground is a drawing: move it with the Select tool."));
        }
        if !battle && !doc.now.level.route.is_aligned() {
            let b = look::wide(ui, true, look::primary(icon::PATH, "Start the path here"));
            if look::tip(b, "Start the path here", "", "The path of the computer karts is numbered again from the finish line.").clicked() {
                doc.edit(|a| a.level.route.align());
            }
        }
        if let Some(o) = original.filter(|o| (o.starts, o.finish) != (doc.now.level.route.starts, doc.now.level.route.finish)) {
            let b = look::wide(ui, true, egui::Button::new(format!("{}  Back to the start of the ROM", icon::ARROW_COUNTER_CLOCKWISE)));
            if b.clicked() {
                doc.edit(|a| (a.level.route.starts, a.level.route.finish) = (o.starts, o.finish));
            }
        }
    }

    // ---- map

    /// `at`: screen position of a point of the map, in tiles.
    pub(super) fn paint_path(&self, g: &egui::Painter, at: &dyn Fn(f32, f32) -> Pos2) {
        let Some(p) = &self.project else { return };
        let race = p.is_race(self.current);
        let areas = &p.docs[&self.current].now.level.route.areas;
        let bounds = |a: &Area| Rect::from_two_pos(at(2.0 * a.x as f32, 2.0 * a.y as f32), at(2.0 * (a.x + a.w) as f32, 2.0 * (a.y + a.h) as f32));
        let target = |a: &Area| at(a.target.0 as f32, a.target.1 as f32);
        let color = |a: &Area| SPEEDS[a.speed as usize & 3].2;
        for (i, a) in areas.iter().enumerate() {
            let on = self.picked == Some(i);
            let edge = if on { Stroke::new(2.5, Color32::WHITE) } else { Stroke::new(1.0, color(a).gamma_multiply(0.8)) };
            g.add(egui::Shape::convex_polygon(corners(a.shape, bounds(a).shrink(0.5)), color(a).gamma_multiply(if on { 0.38 } else { 0.16 }), edge));
        }
        for (i, a) in areas.iter().enumerate() {
            // Nobody goes along the path in a battle: each area only leads to its own dot.
            let (from, to) = if race { (target(a), target(&areas[(i + 1) % areas.len()])) } else { (bounds(a).center(), target(a)) };
            g.line_segment([from, to], Stroke::new(4.0, Color32::from_black_alpha(150)));
            g.line_segment([from, to], Stroke::new(2.0, Color32::WHITE));
        }
        let name = |i: usize, a: &Area| {
            let r = if self.picked == Some(i) { 9.0 } else { (1.1 * self.zoom).clamp(3.0, 8.0) };
            g.circle(target(a), r, color(a), Stroke::new(1.5, Color32::BLACK));
            if r > 6.0 {
                g.text(target(a), Align2::CENTER_CENTER, i + 1, FontId::proportional(r * 1.3), Color32::BLACK);
            }
        };
        areas.iter().enumerate().for_each(|(i, a)| name(i, a));
        if let Some((i, a)) = self.picked.and_then(|i| Some((i, areas.get(i)?))) {
            let r = bounds(a);
            let line = [r.center(), target(a)];
            g.add(egui::Shape::dashed_line(&line, Stroke::new(2.0, color(a)), 5.0, 4.0));
            for c in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()] {
                g.rect(Rect::from_center_size(c, Vec2::splat(9.0)), 2.0, Color32::WHITE, Stroke::new(1.5, Color32::BLACK), StrokeKind::Middle);
            }
            name(i, a);
        }
    }

    /// Grid or players, and the finish line.
    pub(super) fn paint_starts(&self, g: &egui::Painter, at: &dyn Fn(f32, f32) -> Pos2) {
        let Some(p) = &self.project else { return };
        let r = &p.docs[&self.current].now.level.route;
        if let Some(k) = r.finish {
            let (x0, x1, y) = (2.0 * k.x as f32, 2.0 * (k.x + k.w) as f32, k.line as f32 / 8.0);
            if self.tool == Tool::Starts {
                let zone = Rect::from_two_pos(at(x0, 2.0 * k.y as f32), at(x1, 2.0 * (k.y + k.h) as f32));
                g.rect(zone, 0.0, START.gamma_multiply(0.13), Stroke::new(1.0, START.gamma_multiply(0.7)), StrokeKind::Inside);
            }
            let (a, b) = (at(x0, y), at(x1, y));
            let half = (0.3 * self.zoom).clamp(2.0, 5.0);
            let band = Rect::from_min_max(a - vec2(0.0, half), b + vec2(0.0, half));
            look::chequers(g, band, half, Color32::BLACK, Color32::WHITE);
            if self.tool == Tool::Starts {
                for c in [a, b] {
                    g.rect(Rect::from_center_size(c, Vec2::splat(11.0)), 2.0, Color32::WHITE, Stroke::new(1.5, Color32::BLACK), StrokeKind::Middle);
                }
            }
        }
        let battle = matches!(r.starts, Starts::Battle(_));
        for (i, (x, y)) in r.starts.karts().into_iter().enumerate() {
            let c = at(x as f32 / 8.0, y as f32 / 8.0);
            // The karts of a race are 3 tiles apart.
            let r = if battle { 9.0 } else { (1.3 * self.zoom).clamp(4.0, 11.0) };
            g.circle(c, r, START, Stroke::new(1.5, Color32::BLACK));
            let name = if battle { format!("P{}", i + 1) } else { (i + 1).to_string() };
            g.text(c, Align2::CENTER_CENTER, name, FontId::proportional(if battle { 11.0 } else { (r * 1.4).max(9.0) }), Color32::BLACK);
        }
    }
}

fn corners(shape: Shape, r: Rect) -> Vec<Pos2> {
    let (a, b, c, d) = (r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom());
    match shape {
        Shape::Rectangle => vec![a, b, c, d],
        Shape::TopLeft => vec![a, b, d],
        Shape::TopRight => vec![a, b, c],
        Shape::BottomRight => vec![b, c, d],
        Shape::BottomLeft => vec![a, c, d],
    }
}
