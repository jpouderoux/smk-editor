//! Landscapes: their choice for a track, and the "Backgrounds" tab where they are drawn.
use super::*;
use smk_core::background::{Cell, HEIGHT, Layer, ROWS, WIDTH, snes};
use smk_core::gallery;

/// Cells used as a brush.
#[derive(Clone, PartialEq)]
struct Block {
    w: usize,
    cells: Vec<Cell>,
}
impl Block {
    fn h(&self) -> usize {
        self.cells.len() / self.w
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Gesture {
    Paint { from: (i32, i32), last: (i32, i32) },
    Pick((i32, i32)),
}

pub(super) struct SkyEditor {
    pub theme: u8,
    layer: Layer,
    brush: Block,
    palette: u8,
    /// Screen points per pixel, and horizontal position.
    scale: f32,
    offset: f32,
    stroke: Option<(Layer, Gesture)>,
    picking: Option<(i32, i32)>,
    /// The tiles with the current colours.
    sheet: Option<((u8, Layer, u8, u64), TextureHandle)>,
    /// Colour to draw the tiles with, 0: transparent
    ink: u8,
}

impl Default for SkyEditor {
    fn default() -> Self {
        SkyEditor { theme: 0, layer: Layer::Near, brush: Block { w: 1, cells: vec![[0, 0]] }, palette: 0, scale: 5.0, offset: 0.0, stroke: None, picking: None, sheet: None, ink: 1 }
    }
}

/// Pictures of a landscape: both layers, near, far.
pub(super) struct Strip {
    revision: u64,
    pictures: [TextureHandle; 3],
}

/// Stands for the transparent pixels.
fn checker(x: usize, y: usize) -> Color32 {
    if (x / 4 + y / 4) % 2 == 0 { RAISED } else { CARD }
}

pub(super) fn name(t: u8) -> String {
    if let Some(k) = background::custom_index(t) {
        return format!("My background {}", k + 1);
    }
    if t < 0x10 { theme::name(t).into() } else { format!("Deluxe {}", t / 2 - 7) }
}

impl Project {
    /// Landscapes to choose from: the added ones first
    fn all_skies(&self) -> Vec<u8> {
        self.own_skies().into_iter().chain((0..self.rom.tables.themes as u8).map(|n| 2 * n)).collect()
    }
    pub(super) fn strip(&mut self, t: u8, ctx: &egui::Context) -> Option<&Strip> {
        if !self.skies.contains_key(&t) {
            self.skies.insert(t, History::new(Sky::load(&self.rom, t).ok()?, true));
        }
        let sky = &self.skies[&t];
        if self.strips.get(&t).is_none_or(|s| s.revision != sky.revision) {
            let clear: Vec<[u8; 3]> = (0..WIDTH * HEIGHT).map(|i| checker(i % WIDTH, i / WIDTH)).map(|c| [c.r(), c.g(), c.b()]).collect();
            let near = sky.now.draw_over(clear.clone(), &[Layer::Near]);
            let far = sky.now.draw_over(clear, &[Layer::Far]);
            let pictures = [sky.now.draw(&[Layer::Far, Layer::Near]), near, far].map(|picture| {
                let px = picture.into_iter().map(|c| Color32::from_rgb(c[0], c[1], c[2])).collect();
                ctx.load_texture("background", ColorImage::new([WIDTH, HEIGHT], px), TextureOptions::NEAREST)
            });
            self.strips.insert(t, Strip { revision: sky.revision, pictures });
        }
        self.strips.get(&t)
    }
}

/// Part of a landscape and its name, to click on.
fn strip_card(ui: &mut egui::Ui, p: &mut Project, t: u8, on: bool, note: &str) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 76.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, name(t)));
    if ui.is_rect_visible(rect) {
        ui.painter().rect(rect, 11.0, if r.hovered() { RAISED } else { look::BG }, outline(on), StrokeKind::Inside);
        let pic = Rect::from_min_size(rect.min + Vec2::splat(5.0), vec2(rect.width() - 10.0, 44.0));
        if let Some(s) = p.strip(t, ui.ctx()) {
            let uv = Rect::from_min_size(pos2(0.0, 0.0), vec2(pic.width() * HEIGHT as f32 / 44.0 / WIDTH as f32, 1.0));
            ui.painter().add(egui::epaint::RectShape::filled(pic, 7.0, Color32::WHITE).with_texture(s.pictures[0].id(), uv));
        }
        let color = if on { ACCENT } else { TEXT };
        ui.painter().text(pos2(rect.left() + 10.0, rect.bottom() - 14.0), Align2::LEFT_CENTER, name(t), FontId::proportional(13.0), color);
        ui.painter().text(pos2(rect.right() - 10.0, rect.bottom() - 14.0), Align2::RIGHT_CENTER, note, FontId::proportional(11.5), MUTED);
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn area(a: (i32, i32), b: (i32, i32), w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (x, y) = (|v: i32| v.clamp(0, w - 1), |v: i32| v.clamp(0, h - 1));
    (x(a.0.min(b.0)), y(a.1.min(b.1)), x(a.0.max(b.0)), y(a.1.max(b.1)))
}

impl App {
    /// Card of the right panel: background of the current track.
    pub(super) fn background_options(&mut self, ui: &mut egui::Ui) {
        let current = self.current;
        let Some(p) = &mut self.project else { return };
        let (own, now) = { let l = &p.docs[&current].now.level; (l.theme, l.background) };
        let note = |t: u8| if t == own { "same as the ground" } else { "" };
        let r = strip_card(ui, p, now, false, icon::CARET_DOWN).on_hover_text("Choose another background for this track");
        let mut pick = None;
        egui::Popup::menu(&r).show(|ui| {
            ui.set_width(300.0);
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for t in p.all_skies() {
                    if strip_card(ui, p, t, t == now, note(t)).clicked() {
                        pick = Some(t);
                    }
                }
            });
        });
        if let Some(t) = pick
            && t != now
        {
            self.edit(|a| a.level.background = t);
        }
        if ui.button(format!("{}  Draw this background", icon::PENCIL_SIMPLE)).clicked() {
            self.sky.theme = now;
            self.tab = Tab::Backgrounds;
        }
    }

    pub(super) fn sky(&mut self) -> Option<&mut History<Sky>> {
        self.project.as_mut()?.skies.get_mut(&self.sky.theme)
    }

    pub(super) fn backgrounds_tab(&mut self, ctx: &egui::Context) {
        if self.project.as_mut().is_none_or(|p| p.strip(self.sky.theme, ctx).is_none()) {
            self.tab = Tab::Tracks;
            self.error = Some("This background cannot be read.".into());
            return;
        }
        let frame = Frame::new().fill(PANEL).inner_margin(Margin { left: 12, right: 12, top: 10, bottom: 0 });
        egui::SidePanel::left("landscapes").exact_width(262.0).resizable(false).show_separator_line(false).frame(frame).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                self.add_sky_menu(ui);
                let Some(p) = &mut self.project else { return };
                for t in p.all_skies() {
                    let note = if p.skies.get(&t).is_some_and(|s| s.is_modified()) { "modified" } else { "" };
                    if strip_card(ui, p, t, t == self.sky.theme, note).clicked() {
                        self.sky.theme = t;
                        self.sky.stroke = None;
                    }
                }
                ui.add_space(12.0);
            });
        });
        egui::SidePanel::right("landscape tools").exact_width(336.0).resizable(false).show_separator_line(false).frame(frame).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                look::card(ui, icon::PAINT_BRUSH, "Brush", |ui| self.sky_brush(ui));
                look::card(ui, icon::PALETTE, "Colours and tiles", |ui| self.sky_colours(ui));
                look::card(ui, icon::INFO, "About backgrounds", |ui| {
                    let p = self.project.as_ref().unwrap();
                    let users = p.users(self.sky.theme);
                    let text = format!(
                        "{} use this background: a change shows in all of them.\n\nThe near layer hides the far one, except where it is transparent. They move at different speeds when the kart turns.",
                        if users == 1 { "1 track or arena".into() } else { format!("{users} tracks and arenas") }
                    );
                    ui.label(RichText::new(text).size(12.5).color(MUTED));
                });
                ui.add_space(12.0);
            });
        });
        egui::CentralPanel::default().frame(Frame::new().fill(look::BG)).show(ctx, |ui| {
            let view = ui.max_rect();
            dots(ui.painter(), view);
            self.sky_canvas(ui);
            self.messages(ctx, view);
        });
        // A colour or a tile is changed in one go, until the button is released.
        if self.sky.stroke.is_none()
            && !ctx.input(|i| i.pointer.any_down())
            && let Some(s) = self.sky()
        {
            s.end();
        }
    }

    /// Button above the list: a new landscape.
    fn add_sky_menu(&mut self, ui: &mut egui::Ui) {
        let shown = self.sky.theme;
        let Some(p) = &mut self.project else { return };
        let room = p.own_skies().len() < background::CUSTOM_MAX;
        let r = look::wide(ui, room, look::primary(icon::PLUS, "Add a background"));
        let mut new = None;
        egui::Popup::menu(&r).show(|ui| {
            ui.set_width(230.0);
            if ui.button(format!("{}  Copy of {}", icon::COPY, name(shown))).clicked() {
                new = Some(p.skies[&shown].now.clone().own());
            }
            for (k, (sky, theme, ..)) in gallery::SKIES.iter().enumerate() {
                if ui.button(format!("{}  {sky}, {}", icon::SPARKLE, theme::name(*theme))).clicked() {
                    new = Some(gallery::sky(&p.rom, k));
                }
            }
        });
        match new {
            Some(Ok(sky)) => {
                if let Some(t) = p.add_sky(sky, true) {
                    self.sky.theme = t;
                    self.sky.stroke = None;
                    self.status = "Background added: choose it for a track in the Tracks tab.".into();
                }
            }
            Some(Err(e)) => self.error = Some(e),
            None => {}
        }
    }

    pub(super) fn remove_sky(&mut self, t: u8) {
        let Some(p) = &mut self.project else { return };
        for d in p.docs.values_mut().filter(|d| d.now.level.background == t) {
            d.edit(|a| a.level.background = a.level.theme);
        }
        p.skies.remove(&t);
        p.strips.remove(&t);
        self.sky.theme = 0;
        self.sky.stroke = None;
    }

    /// Colours and tiles of an added landscape.
    fn sky_colours(&mut self, ui: &mut egui::Ui) {
        let t = self.sky.theme;
        let small = |t: &str| RichText::new(t).size(12.0).color(MUTED);
        if background::custom_index(t).is_none() {
            ui.label(small("The colours and tiles of the game serve several tracks: they cannot be changed. Add a background (a copy of this one) to paint your own."));
            return;
        }
        let e = &mut self.sky;
        let Some(p) = &mut self.project else { return };
        let Some(doc) = p.skies.get_mut(&t) else { return };
        let mut change: Option<(usize, u16)> = None;
        let mut button = |ui: &mut egui::Ui, doc: &History<Sky>, c: usize, text: &str| {
            let old = doc.now.rgb(c);
            let mut rgb = old;
            if ui.color_edit_button_srgb(&mut rgb).on_hover_text(text).changed() && snes(rgb) != doc.now.palette[c] {
                change = Some((c, snes(rgb)));
            }
        };
        ui.horizontal(|ui| {
            ui.label("Sky");
            button(ui, doc, 0, "Colour behind the two layers");
            ui.add_space(12.0);
            ui.label("Brush");
            for k in 1..4 {
                button(ui, doc, e.layer.base() + 4 * e.palette as usize + k, "Used by every cell with these three colours");
            }
        });
        if let Some((c, v)) = change {
            doc.begin();
            doc.edit(|s| s.palette[c] = v);
        }
        // The first tile of the brush
        let tile = e.brush.cells[0][0] as usize;
        let uses = doc.now.uses();
        if tile >= doc.now.count() {
            return;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let side = 18.0;
            let (rect, r) = ui.allocate_exact_size(Vec2::splat(8.0 * side), Sense::click_and_drag());
            for k in 0..64 {
                let cell = Rect::from_min_size(rect.min + vec2((k % 8) as f32, (k / 8) as f32) * side, Vec2::splat(side));
                let v = doc.now.pixel(tile, k % 8, k / 8);
                let c = if v == 0 { checker(4 * (k % 8), 4 * (k / 8)) } else { let c = doc.now.rgb(e.layer.base() + 4 * e.palette as usize + v as usize); Color32::from_rgb(c[0], c[1], c[2]) };
                ui.painter().rect_filled(cell.shrink(0.5), 0.0, c);
            }
            if let Some(pos) = r.interact_pointer_pos().filter(|q| rect.contains(*q)) {
                let c = (pos - rect.min) / side;
                let (x, y) = ((c.x as usize).min(7), (c.y as usize).min(7));
                if doc.now.pixel(tile, x, y) != e.ink {
                    doc.begin();
                    doc.edit(|s| s.set_pixel(tile, x, y, e.ink));
                }
            }
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    for v in 0..4u8 {
                        let (rect, r) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                        r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, v == e.ink, format!("Ink {v}")));
                        let c = doc.now.rgb(e.layer.base() + 4 * e.palette as usize + v as usize);
                        let c = if v == 0 { RAISED } else { Color32::from_rgb(c[0], c[1], c[2]) };
                        ui.painter().rect(rect, 5.0, c, outline(v == e.ink), StrokeKind::Outside);
                        if v == 0 {
                            ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon::ERASER, FontId::proportional(14.0), TEXT);
                        }
                        if r.on_hover_text(if v == 0 { "Transparent" } else { "Draw with this colour" }).clicked() {
                            e.ink = v;
                        }
                    }
                });
                ui.label(small(&format!("Tile {}, shown {} times", tile + 1, uses[tile])));
                let empty = (0..doc.now.count()).find(|&n| (0..64).all(|k| doc.now.pixel(n, k % 8, k / 8) == 0));
                let free = (0..doc.now.count()).rev().find(|&n| uses[n] == 0 && Some(n) != empty && n != tile);
                let b = ui.add_enabled(free.is_some(), egui::Button::new(format!("{}  Separate tile", icon::COPY)));
                if b.on_hover_text("A copy of this tile in a free place, to change it without changing the cells that show this one").clicked()
                    && let Some(n) = free
                {
                    doc.edit(|s| s.tiles.copy_within(16 * tile..16 * tile + 16, 16 * n));
                    let look = e.brush.cells[0][1];
                    e.brush = Block { w: 1, cells: vec![[n as u8, look]] };
                }
            });
        });
        ui.add_space(4.0);
        let layer = e.layer;
        let which = if layer == Layer::Near { "near" } else { "far" };
        let size = format!("{} x {HEIGHT}", 8 * layer.width());
        let (mut import, mut save) = (false, false);
        ui.horizontal(|ui| {
            import = ui.button(format!("{}  Import a picture", icon::DOWNLOAD_SIMPLE)).on_hover_text(format!("PNG for the {which} layer, {size} pixels (another size is stretched). Transparent parts show what is behind. The game has 8 groups of 3 colours and {} tiles for both layers: the picture is simplified to fit.", background::TILES_MAX)).clicked();
            save = ui.button(format!("{}  Save it", icon::IMAGE)).on_hover_text(format!("The {which} layer as a PNG of {size} pixels, to change it in another program")).clicked();
        });
        if ui.button(format!("{}  Delete this background", icon::TRASH)).clicked() {
            self.ask = Some(Ask::RemoveSky(t));
        }
        if import {
            self.import_sky(layer);
        }
        if save {
            self.save_sky(layer);
        }
    }

    fn import_sky(&mut self, layer: Layer) {
        let Some(path) = rfd::FileDialog::new().set_title("Import a picture").add_filter("PNG picture", &["png", "PNG"]).pick_file() else { return };
        let wide = 8 * layer.width() as u32;
        let Some(doc) = self.sky() else { return };
        let read = || {
            let mut img = image::open(&path).map_err(|e| format!("{}: {e}", path.display()))?.to_rgba8();
            if img.dimensions() != (wide, HEIGHT as u32) {
                img = image::imageops::resize(&img, wide, HEIGHT as u32, image::imageops::FilterType::Triangle);
            }
            doc.now.import(layer, &img.pixels().map(|p| p.0).collect::<Vec<_>>())
        };
        match read() {
            Ok(new) => doc.edit(|s| *s = new),
            Err(e) => self.error = Some(capital(&e)),
        }
    }

    fn save_sky(&mut self, layer: Layer) {
        let Some(doc) = self.sky() else { return };
        let sky = doc.now.clone();
        let Some(out) = rfd::FileDialog::new().add_filter("png", &["png"]).set_file_name(format!("{}.png", name(self.sky.theme))).save_file() else { return };
        if self.project.as_ref().is_some_and(|p| cli::same_file(&p.path, &out)) {
            self.error = Some("Choose another file: the source ROM is never overwritten.".into());
            return;
        }
        let wide = 8 * layer.width();
        let mut px = vec![[0u8; 4]; wide * HEIGHT];
        for i in 0..ROWS * layer.width() {
            let (x, y) = (i % layer.width(), i / layer.width());
            for (k, c) in sky.pixels(layer, sky.cell(layer, x, y)).into_iter().enumerate().filter(|c| c.1 != 0) {
                let [r, g, b] = sky.rgb(c);
                px[(8 * y + k / 8) * wide + 8 * x + k % 8] = [r, g, b, 255];
            }
        }
        match image::save_buffer_with_format(&out, &px.concat(), wide as u32, HEIGHT as u32, image::ColorType::Rgba8, image::ImageFormat::Png) {
            Ok(()) => self.status = format!("{} written", out.file_name().unwrap_or_default().to_string_lossy()),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn sky_brush(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let Some(p) = &self.project else { return };
        let (sky, revision) = (&p.skies[&self.sky.theme].now, p.skies[&self.sky.theme].revision);
        let e = &mut self.sky;
        ui.horizontal(|ui| {
            for (l, text) in [(Layer::Near, "Near layer"), (Layer::Far, "Far layer")] {
                if ui.add(egui::Button::selectable(e.layer == l, text)).on_hover_text("The two layers have their own colours").clicked() {
                    e.layer = l;
                }
            }
        });
        // Tiles
        let key = (e.theme, e.layer, e.palette, revision);
        if e.sheet.as_ref().is_none_or(|s| s.0 != key) {
            let mut img = ColorImage::filled([128, 128], look::BG);
            for n in 0..sky.count() {
                for (k, c) in sky.pixels(e.layer, [n as u8, e.palette << 2]).into_iter().enumerate() {
                    let c = if c == 0 { checker(k % 8, k / 8) } else { let c = sky.rgb(c); Color32::from_rgb(c[0], c[1], c[2]) };
                    img.pixels[(n / 16 * 8 + k / 8) * 128 + n % 16 * 8 + k % 8] = c;
                }
            }
            e.sheet = Some((key, ctx.load_texture("landscape tiles", img, TextureOptions::NEAREST)));
        }
        let rows = sky.count().div_ceil(16).max(1);
        let side = (ui.available_width() / 16.0).floor();
        let (rect, r) = ui.allocate_exact_size(vec2(16.0, rows as f32) * side, Sense::click_and_drag());
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, rows as f32 / 16.0));
        ui.painter().image(e.sheet.as_ref().unwrap().1.id(), rect, uv, Color32::WHITE);
        // Layer and other bits that the game sets on every cell
        let keep = sky.cell(e.layer, 0, 0)[1] & 0x23;
        if let Some(pos) = r.interact_pointer_pos() {
            let c = (((pos.x - rect.left()) / side).floor() as i32, ((pos.y - rect.top()) / side).floor() as i32);
            let from = *e.picking.get_or_insert(c);
            let (x0, y0, x1, y1) = area(from, c, 16, rows as i32);
            let (last, look) = (sky.count() as i32 - 1, e.palette << 2 | keep);
            let cells = (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| [(y * 16 + x).min(last) as u8, look])).collect();
            e.brush = Block { w: (x1 - x0 + 1) as usize, cells };
        } else {
            e.picking = None;
        }
        for c in &e.brush.cells {
            let at = rect.min + vec2((c[0] % 16) as f32, (c[0] / 16) as f32) * side;
            ui.painter().rect_stroke(Rect::from_min_size(at, Vec2::splat(side)), 0.0, Stroke::new(1.5, ACCENT), StrokeKind::Inside);
        }
        // Colours
        ui.label(RichText::new("Colours").size(12.0).color(MUTED));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for n in 0..8u8 {
                let (rect, r) = ui.allocate_exact_size(vec2(33.0, 24.0), Sense::click());
                r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, n == e.palette, format!("Colours {}", n + 1)));
                for k in 0..3 {
                    let c = sky.rgb(e.layer.base() + n as usize * 4 + k + 1);
                    let band = Rect::from_min_size(rect.min + vec2(11.0 * k as f32, 0.0), vec2(11.0, 24.0));
                    ui.painter().rect_filled(band, 0.0, Color32::from_rgb(c[0], c[1], c[2]));
                }
                ui.painter().rect_stroke(rect, 3.0, outline(n == e.palette), StrokeKind::Outside);
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    e.palette = n;
                    e.brush.cells.iter_mut().for_each(|c| c[1] = c[1] & !0x1c | n << 2);
                }
            }
        });
        // The brush itself
        let w = e.brush.w;
        let turn = |ui: &mut egui::Ui, brush: &mut Block, sign: &str, name: &str, bit: u8| {
            if look::tip(look::icon_button(ui, sign, name, false, true, 34.0), name, "", "").clicked() {
                if bit == 0x40 {
                    brush.cells.chunks_mut(w).for_each(|row| row.reverse());
                } else {
                    let rows: Vec<Vec<Cell>> = brush.cells.chunks(w).rev().map(|r| r.to_vec()).collect();
                    brush.cells = rows.concat();
                }
                brush.cells.iter_mut().for_each(|c| c[1] ^= bit);
            }
        };
        ui.horizontal(|ui| {
            turn(ui, &mut e.brush, icon::FLIP_HORIZONTAL, "Flip left / right", 0x40);
            turn(ui, &mut e.brush, icon::FLIP_VERTICAL, "Flip upside down", 0x80);
            let empty = (0..sky.count()).find(|&n| sky.pixels(Layer::Near, [n as u8, 0]).iter().all(|&c| c == 0));
            let b = look::icon_button(ui, icon::ERASER, "Eraser", false, empty.is_some(), 34.0);
            if look::tip(b, "Eraser", "", "A transparent tile: the far layer or the sky shows through.").clicked()
                && let Some(n) = empty
            {
                e.brush = Block { w: 1, cells: vec![[n as u8, keep]] };
            }
            ui.add_space(6.0);
            // Preview
            let w = e.brush.w;
            let (rows, z) = (e.brush.h(), (34.0 / (8 * e.brush.h()) as f32).min(150.0 / (8 * w) as f32));
            let (rect, _) = ui.allocate_exact_size(vec2((8 * w) as f32, (8 * rows) as f32) * z, Sense::hover());
            let c = sky.rgb(0);
            ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(c[0], c[1], c[2]));
            for (i, cell) in e.brush.cells.iter().enumerate() {
                let at = rect.min + vec2((i % w * 8) as f32, (i / w * 8) as f32) * z;
                for (k, c) in sky.pixels(e.layer, *cell).into_iter().enumerate().filter(|c| c.1 != 0) {
                    let c = sky.rgb(c);
                    let r = Rect::from_min_size(at + vec2((k % 8) as f32, (k / 8) as f32) * z, Vec2::splat(z));
                    ui.painter().rect_filled(r, 0.0, Color32::from_rgb(c[0], c[1], c[2]));
                }
            }
        });
        ui.label(RichText::new("Left button: paint. Right button: pick a tile, or drag to pick a block.").size(12.0).color(MUTED));
    }

    fn sky_canvas(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let t = self.sky.theme;
        let mut reset = false;
        Frame::new().inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 0 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(name(t)).font(look::title_font(22.0)).color(Color32::WHITE));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if look::icon_button(ui, icon::PLUS, "Zoom in", false, true, 32.0).on_hover_text("Zoom in").clicked() {
                        self.sky.zoom(1.25);
                    }
                    if look::icon_button(ui, icon::MINUS, "Zoom out", false, true, 32.0).on_hover_text("Zoom out").clicked() {
                        self.sky.zoom(0.8);
                    }
                    let on = self.project.as_ref().is_some_and(|p| p.skies[&t].is_modified() && p.skies[&t].saved().is_some());
                    reset = ui.add_enabled(on, egui::Button::new(format!("{}  Back to the version of the ROM", icon::CLOCK_COUNTER_CLOCKWISE))).clicked();
                });
            });
        });
        if reset
            && let Some(p) = &mut self.project
            && let Some(s) = p.skies.get_mut(&t)
            && let Some(old) = s.saved().cloned()
        {
            s.edit(|s| *s = old);
        }
        if ui.ui_contains_pointer() {
            let (wheel, zoom) = ctx.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            self.sky.offset -= wheel.x + wheel.y;
            if zoom != 1.0 {
                self.sky.zoom(zoom);
            }
        }
        let z = self.sky.scale;
        self.sky.offset = self.sky.offset.clamp(0.0, (WIDTH as f32 * z - ui.available_width()).max(0.0));
        let Some(p) = &mut self.project else { return };
        let Some(pictures) = p.strip(t, &ctx).map(|s| s.pictures.each_ref().map(|t| t.id())) else { return };
        let Some(doc) = p.skies.get_mut(&t) else { return };
        let e = &mut self.sky;
        let out = egui::ScrollArea::horizontal().auto_shrink(false).horizontal_scroll_offset(e.offset).scroll_source(egui::scroll_area::ScrollSource::SCROLL_BAR).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, (layer, title)) in [(None, "In the game"), (Some(Layer::Near), "Near layer"), (Some(Layer::Far), "Far layer, twice as short and repeated")].into_iter().enumerate() {
                ui.add_space(14.0);
                let size = vec2(WIDTH as f32, HEIGHT as f32) * z;
                let (label, _) = ui.allocate_exact_size(vec2(size.x, 24.0), Sense::hover());
                let color = if layer == Some(e.layer) { ACCENT } else { MUTED };
                ui.painter().text(pos2(ui.clip_rect().left() + 16.0, label.center().y), Align2::LEFT_CENTER, title, look::bold(12.5), color);
                let (rect, r) = ui.allocate_exact_size(size, Sense::click_and_drag());
                ui.painter().image(pictures[i], rect, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
                let Some(layer) = layer else { continue };
                let step = 8.0 * z;
                let g = ui.painter_at(rect);
                let line = Stroke::new(1.0, Color32::from_black_alpha(45));
                for x in 1..WIDTH / 8 {
                    g.vline(rect.left() + x as f32 * step, rect.y_range(), line);
                }
                for y in 1..ROWS {
                    g.hline(rect.x_range(), rect.top() + y as f32 * step, line);
                }
                e.paint(ui, layer, rect, &r, doc);
            }
        });
        e.offset = out.state.offset.x;
    }
}

impl SkyEditor {
    fn zoom(&mut self, factor: f32) {
        let old = self.scale;
        self.scale = (old * factor).clamp(2.0, 8.0);
        self.offset *= self.scale / old;
    }

    /// Put the brush so that its first cell is at (x, y).
    fn stamp(&self, layer: Layer, sky: &mut Sky, x: i32, y: i32) {
        for (i, &c) in self.brush.cells.iter().enumerate() {
            let (x, y) = (x + (i % self.brush.w) as i32, y + (i / self.brush.w) as i32);
            if (0..(WIDTH / 8) as i32).contains(&x) && (0..ROWS as i32).contains(&y) {
                sky.set(layer, x as usize % layer.width(), y as usize, c);
            }
        }
    }

    fn paint(&mut self, ui: &egui::Ui, layer: Layer, rect: Rect, r: &egui::Response, doc: &mut History<Sky>) {
        let step = 8.0 * self.scale;
        let (left, right, down, pos) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.secondary_pressed(), i.pointer.any_down(), i.pointer.latest_pos()));
        let Some(pos) = pos else { return };
        let c = (((pos.x - rect.left()) / step).floor() as i32, ((pos.y - rect.top()) / step).floor() as i32);
        if r.contains_pointer() && self.stroke.is_none() && (left || right) {
            self.layer = layer;
            if left {
                doc.begin();
                doc.edit(|s| self.stamp(layer, s, c.0, c.1));
                self.stroke = Some((layer, Gesture::Paint { from: c, last: c }));
            } else {
                self.stroke = Some((layer, Gesture::Pick(c)));
            }
        }
        let (w, h) = (self.brush.w as i32, self.brush.h() as i32);
        let frame = |x: i32, y: i32, w: i32, h: i32, color: Color32| {
            let r = Rect::from_min_size(rect.min + vec2(x as f32, y as f32) * step, vec2(w as f32, h as f32) * step);
            let g = ui.painter_at(rect.expand(2.0));
            g.rect_stroke(r, 0.0, Stroke::new(3.0, Color32::BLACK), StrokeKind::Middle);
            g.rect_stroke(r, 0.0, Stroke::new(1.5, color), StrokeKind::Middle);
        };
        match self.stroke {
            Some((l, Gesture::Paint { from, last })) if l == layer => {
                if c != last {
                    // Every cell between the two positions, on the grid of the first block
                    let n = (c.0 - last.0).abs().max((c.1 - last.1).abs());
                    let grid = |v: i32, from: i32, size: i32| from + (v - from).div_euclid(size) * size;
                    doc.edit(|s| {
                        for i in 1..=n {
                            let at = |a: i32, b: i32| a + ((b - a) as f32 * i as f32 / n as f32).round() as i32;
                            self.stamp(layer, s, grid(at(last.0, c.0), from.0, w), grid(at(last.1, c.1), from.1, h));
                        }
                    });
                    self.stroke = Some((layer, Gesture::Paint { from, last: c }));
                }
                if !down {
                    doc.end();
                    self.stroke = None;
                }
            }
            Some((l, Gesture::Pick(from))) if l == layer => {
                let (x0, y0, x1, y1) = area(from, c, (WIDTH / 8) as i32, ROWS as i32);
                frame(x0, y0, x1 - x0 + 1, y1 - y0 + 1, Color32::WHITE);
                if !down {
                    let sky = &doc.now;
                    let cells: Vec<Cell> = (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| sky.cell(layer, x as usize % layer.width(), y as usize))).collect();
                    self.palette = cells[0][1] >> 2 & 7;
                    self.brush = Block { w: (x1 - x0 + 1) as usize, cells };
                    self.stroke = None;
                }
            }
            None if r.contains_pointer() => frame(c.0, c.1, w, h, ACCENT),
            _ => {}
        }
    }
}
