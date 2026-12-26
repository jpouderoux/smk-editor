//! Road tool: a closed line drawn with a few dots, from which the whole track is made.
use super::*;
use smk_core::circuit::{self, Plan};

impl App {
    /// The line being drawn. The first time, it follows the track.
    fn plan(&mut self) -> Option<Plan> {
        let current = self.current;
        let p = self.project.as_mut()?;
        if !p.is_race(current) {
            return None;
        }
        let level = &p.docs[&current].now.level;
        let (theme, route) = (level.theme, level.route.clone());
        let g = p.grounds(theme);
        let (&road, &ground) = (g.0.first()?, g.1.first()?);
        let doc = p.docs.get_mut(&current)?;
        if doc.now.road.is_none() {
            // Not a change yet: nothing to undo.
            return Some(Plan::follow(&route, road, ground));
        }
        doc.now.road.clone()
    }

    pub(super) fn road_options(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let small = |t: &str| RichText::new(t).size(12.0).color(MUTED);
        let Some(plan) = self.plan() else {
            ui.label(small("The stripes of Rainbow Road follow the road: this scenery can only be drawn by hand."));
            return;
        };
        let current = self.current;
        let p = self.project.as_mut().unwrap();
        let (theme, sky) = { let l = &p.docs[&current].now.level; (l.theme, l.background) };
        let grounds = p.grounds(theme);
        let level = &p.docs[&current].now.level;
        let skin = &p.skins[&(theme, sky)];
        let mut new = plan.clone();
        ui.label(small("Drag the dots. Click beside the road: one more dot. Right click on a dot: remove it."));
        ui.horizontal(|ui| {
            for (round, name) in [(true, "Bends"), (false, "Right angles")] {
                if ui.add(egui::Button::selectable(new.round == round, name).min_size(vec2(110.0, 28.0))).clicked() {
                    new.round = round;
                }
            }
        });
        let r = ui.horizontal(|ui| {
            ui.label("Width");
            ui.add(egui::Slider::new(&mut new.width, 8.0..=20.0).step_by(1.0).fixed_decimals(0).suffix(" tiles"))
        });
        // The mean colour of the usual tile of each kind
        let color = |kind: u8| (0..=255u8).filter(|&t| skin.theme.used[t as usize] && skin.theme.surface[t as usize] == kind).max_by_key(|&t| level.map.iter().filter(|m| **m == t).count()).map_or(RAISED, |t| skin.mean[t as usize]);
        for (title, list, chosen) in [("Road", &grounds.0, &mut new.road), ("Around", &grounds.1, &mut new.ground)] {
            ui.label(small(title));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                for (i, &k) in list.iter().enumerate() {
                    let same = list[..i].iter().filter(|&&o| theme::surface_name(o) == theme::surface_name(k)).count();
                    let name = capital(theme::surface_name(k)) + &if same > 0 { format!(" {}", same + 1) } else { String::new() };
                    if look::swatch_button(ui, *chosen == k, &name, color(k)).clicked() {
                        *chosen = k;
                    }
                }
            });
        }
        ui.checkbox(&mut new.items, "Item panels, coins and oil");
        ui.checkbox(&mut new.scatter, "Scenery around the road").on_hover_text("Small things of this theme: bushes, rocks, puddles...");
        ui.horizontal(|ui| {
            if ui.button("Simple loop").on_hover_text("Start again from a loop").clicked() {
                new = Plan { items: new.items, scatter: new.scatter, ..Plan::simple(theme, new.road, new.ground) };
            }
            if ui.button("Follow this track").on_hover_text("Dots along the path of the computer karts of the current map").clicked() {
                new.points = Plan::follow(&level.route, 0, 0).points;
            }
        });
        let doc = p.docs.get_mut(&current).unwrap();
        if r.inner.drag_started() {
            doc.begin();
        }
        if new != plan {
            doc.edit(|a| a.road = Some(new.clone()));
        }
        if r.inner.drag_stopped() {
            doc.end();
        }
        let ok = if new.road == new.ground { Err("The road and what is around it must be different.".to_string().into()) } else { circuit::check(&new) };
        if let Err(e) = &ok {
            ui.label(RichText::new(format!("{}  {e}", icon::WARNING, e = e.text)).size(13.0).color(WARN));
        }
        let b = look::wide(ui, ok.is_ok() && self.job.is_none(), look::primary(icon::MAGIC_WAND, "Draw the track"));
        let help = "Draws the whole map again from this line: borders, finish line, starts, computer karts, items. Ctrl+Z brings the old map back.";
        if look::tip(b, "Draw the track", "", help).clicked() {
            self.start_road(ctx);
        }
    }

    pub(super) fn start_road(&mut self, ctx: &egui::Context) {
        let Some(plan) = self.plan() else { return };
        let Some(p) = &mut self.project else { return };
        let level = p.docs[&self.current].now.level.clone();
        let (kit, rom) = ((*p.kit(level.theme)).clone(), p.rom.clone());
        self.start_job("Drawing the track...", ctx, move || circuit::draw(&rom, &kit, &level, &plan).map(|(l, failed)| Done::Road(Box::new(l), failed)));
    }

    // ---- map

    fn point_under(&self, plan: &Plan, f: Vec2) -> Option<usize> {
        let far = |q: &(f32, f32)| (vec2(q.0, q.1) - f).length();
        let best = (0..plan.points.len()).min_by(|&a, &b| far(&plan.points[a]).total_cmp(&far(&plan.points[b])))?;
        (far(&plan.points[best]) < (11.0 / self.zoom).max(1.5)).then_some(best)
    }

    /// A dot to move: the one under the pointer, or a new one on the nearest part of the line.
    pub(super) fn press_road(&mut self, f: Vec2) -> Option<usize> {
        let mut plan = self.plan()?;
        if let Some(n) = self.point_under(&plan, f) {
            self.edit(|a| a.road = Some(plan));
            return Some(n);
        }
        let n = plan.points.len();
        let away = |i: usize| {
            let (a, b) = (plan.points[i], plan.points[(i + 1) % n]);
            let (a, b) = (vec2(a.0, a.1), vec2(b.0, b.1));
            let t = ((f - a).dot(b - a) / (b - a).length_sq().max(0.01)).clamp(0.0, 1.0);
            (a + (b - a) * t - f).length()
        };
        let at = if n < 3 { n } else { (0..n).min_by(|&i, &j| away(i).total_cmp(&away(j))).unwrap() + 1 };
        plan.points.insert(at, (f.x, f.y));
        self.edit(|a| a.road = Some(plan));
        Some(at)
    }
    pub(super) fn drag_point(&mut self, n: usize, f: Vec2) {
        let c = |v: f32| v.clamp(4.0, SIZE as f32 - 4.0);
        self.edit(|a| if let Some(q) = a.road.as_mut().and_then(|r| r.points.get_mut(n)) { *q = (c(f.x), c(f.y)) });
    }
    /// Right angles: the dots stay on their grid.
    pub(super) fn release_point(&mut self) {
        self.edit(|a| if let Some(r) = &mut a.road && !r.round { r.points = circuit::snap(r).points });
    }
    pub(super) fn remove_point(&mut self, f: Vec2) {
        let Some(mut plan) = self.plan() else { return };
        if let Some(n) = self.point_under(&plan, f) {
            if plan.points.len() <= 3 {
                self.status = "Three dots at least.".into();
                return;
            }
            plan.points.remove(n);
            self.edit(|a| a.road = Some(plan));
        }
    }

    pub(super) fn paint_road(&mut self, g: &egui::Painter, at: &dyn Fn(f32, f32) -> Pos2) {
        let Some(plan) = self.plan() else { return };
        let trouble = circuit::check(&plan).err();
        let color = if trouble.is_none() { ACCENT } else { BAD };
        let shown = circuit::snap(&plan);
        let line: Vec<Pos2> = circuit::line(&shown).into_iter().map(|q| at(q.0, q.1)).collect();
        if line.len() > 2 {
            let road = circuit::footprint(&plan);
            for (y, row) in road.chunks(SIZE).enumerate() {
                let mut x = 0;
                for run in row.chunk_by(|a, b| a == b) {
                    if run[0] {
                        g.rect_filled(Rect::from_min_max(at(x as f32, y as f32), at((x + run.len()) as f32, y as f32 + 1.0)), 0.0, color.gamma_multiply(0.32));
                    }
                    x += run.len();
                }
            }
            g.add(egui::Shape::closed_line(line.clone(), Stroke::new(4.0, Color32::from_black_alpha(170))));
            g.add(egui::Shape::closed_line(line.clone(), Stroke::new(2.0, color)));
            // Direction of the race
            for i in (0..line.len()).step_by((line.len() / 14).max(1)) {
                let d = (line[(i + 2) % line.len()] - line[i]).normalized();
                let (tip, side) = (line[i] + d * 9.0, vec2(-d.y, d.x) * 6.0);
                g.add(egui::Shape::convex_polygon(vec![tip, line[i] + side, line[i] - side], color, Stroke::new(1.0, Color32::BLACK)));
            }
        }
        for (i, q) in plan.points.iter().enumerate() {
            let on = self.drag == Drag::Point(i);
            g.circle(at(q.0, q.1), 7.0, if on { ACCENT } else { Color32::WHITE }, Stroke::new(2.0, Color32::BLACK));
        }
        if let Some(q) = trouble.and_then(|t| t.place) {
            for (wide, c) in [(7.0, Color32::BLACK), (4.0, BAD)] {
                g.circle_stroke(at(q.0, q.1), (shown.width * self.zoom * 0.7).max(16.0), Stroke::new(wide, c));
            }
        }
    }
}
