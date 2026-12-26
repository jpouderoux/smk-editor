//! Look of the window: colours, fonts, and the small widgets shared by the panels.
use egui::epaint::Shadow;
use egui::{Align2, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, WidgetType, vec2};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(13, 16, 27);
pub const PANEL: Color32 = Color32::from_rgb(20, 24, 38);
pub const CARD: Color32 = Color32::from_rgb(30, 35, 54);
pub const RAISED: Color32 = Color32::from_rgb(44, 51, 77);
pub const LINE: Color32 = Color32::from_rgb(46, 53, 80);
pub const TEXT: Color32 = Color32::from_rgb(226, 231, 245);
pub const MUTED: Color32 = Color32::from_rgb(146, 155, 184);
/// Yellow of an item block, with dark text on it.
pub const ACCENT: Color32 = Color32::from_rgb(255, 198, 61);
pub const ON_ACCENT: Color32 = Color32::from_rgb(38, 28, 4);
pub const GOOD: Color32 = Color32::from_rgb(98, 217, 150);
pub const WARN: Color32 = Color32::from_rgb(255, 176, 84);
pub const BAD: Color32 = Color32::from_rgb(255, 112, 112);

pub fn title_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("title".into()))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    let files: [(&str, &[u8]); 3] = [
        ("noto", include_bytes!("../assets/fonts/NotoSans-Regular.ttf")),
        ("bold", include_bytes!("../assets/fonts/NotoSans-Bold.ttf")),
        ("title", include_bytes!("../assets/fonts/BarlowSemiCondensed-SemiBold.ttf")),
    ];
    for (name, data) in files {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(data)));
    }
    let text = fonts.families.get_mut(&FontFamily::Proportional).unwrap();
    text.insert(0, "noto".into());
    let text = text.clone();
    for name in ["bold", "title"] {
        let list = std::iter::once(name.to_string()).chain(text.iter().cloned()).collect();
        fonts.families.insert(FontFamily::Name(name.into()), list);
    }
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size.y = 26.0;
        s.spacing.menu_margin = Margin::same(8);
        s.spacing.slider_width = 150.0;
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        let v = &mut s.visuals;
        v.panel_fill = PANEL;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::same(14);
        v.menu_corner_radius = CornerRadius::same(10);
        v.extreme_bg_color = BG;
        v.faint_bg_color = Color32::from_rgb(36, 42, 64);
        v.override_text_color = None;
        v.weak_text_color = Some(MUTED);
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0, ON_ACCENT);
        v.slider_trailing_fill = true;
        v.popup_shadow = shadow();
        v.window_shadow = shadow();
        let w = &mut v.widgets;
        for (state, fill, text) in [
            (&mut w.noninteractive, CARD, TEXT),
            (&mut w.inactive, RAISED, TEXT),
            (&mut w.hovered, Color32::from_rgb(58, 67, 100), Color32::WHITE),
            (&mut w.active, Color32::from_rgb(70, 80, 118), Color32::WHITE),
            (&mut w.open, RAISED, Color32::WHITE),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::NONE;
            state.fg_stroke = Stroke::new(1.0, text);
            state.corner_radius = CornerRadius::same(8);
            state.expansion = 0.0;
        }
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    });
}

pub fn shadow() -> Shadow {
    Shadow { offset: [0, 6], blur: 22, spread: 0, color: Color32::from_black_alpha(120) }
}

/// Bar laid over the map.
pub fn floating() -> Frame {
    Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(14).inner_margin(6).shadow(shadow())
}

/// Titled block of the right panel.
pub fn card<R>(ui: &mut Ui, icon: &str, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let r = Frame::new().fill(CARD).corner_radius(12).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon).size(17.0).color(ACCENT));
            ui.label(RichText::new(title).font(title_font(17.0)).color(Color32::WHITE));
        });
        add(ui)
    });
    r.inner
}

pub fn primary(icon: &str, text: &str) -> Button<'static> {
    let text = RichText::new(format!("{icon}  {text}")).font(bold(14.0)).color(ON_ACCENT);
    Button::new(text).fill(ACCENT).corner_radius(9)
}
/// Button as wide as its panel, text in the middle.
pub fn wide(ui: &mut Ui, enabled: bool, button: Button<'_>) -> Response {
    let size = vec2(ui.available_width(), 36.0);
    ui.allocate_ui_with_layout(size, egui::Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| ui.add_enabled(enabled, button)).inner
}
pub fn danger(text: &str) -> Button<'static> {
    Button::new(RichText::new(text).font(bold(14.0)).color(Color32::from_rgb(45, 8, 8))).fill(BAD).corner_radius(9)
}

/// Square button with an icon. `on`: pressed state.
pub fn icon_button(ui: &mut Ui, icon: &str, name: &str, on: bool, enabled: bool, size: f32) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), if enabled { Sense::click() } else { Sense::hover() });
    r.widget_info(|| WidgetInfo::selected(WidgetType::Button, enabled, on, name));
    let hover = ui.ctx().animate_bool(r.id, r.hovered() && enabled);
    let fill = if on { ACCENT } else { RAISED.gamma_multiply(hover) };
    ui.painter().rect_filled(rect, 9.0, fill);
    let color = match () {
        _ if on => ON_ACCENT,
        _ if !enabled => MUTED.gamma_multiply(0.4),
        _ => TEXT.lerp_to_gamma(Color32::WHITE, hover),
    };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(size * 0.52), color);
    if enabled { r.on_hover_cursor(egui::CursorIcon::PointingHand) } else { r }
}

/// Tooltip: name, key, explanation.
pub fn tip(r: Response, name: &str, key: &str, help: &str) -> Response {
    r.on_hover_ui(|ui| {
        ui.set_max_width(260.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(name).font(bold(13.0)).color(Color32::WHITE));
            if !key.is_empty() {
                Frame::new().fill(RAISED).corner_radius(5).inner_margin(Margin::symmetric(6, 1)).show(ui, |ui| ui.label(RichText::new(key).size(11.0).color(ACCENT)));
            }
        });
        if !help.is_empty() {
            ui.label(RichText::new(help).color(MUTED));
        }
    })
}

/// Coloured square followed by text, to pick a kind of ground.
pub fn swatch_button(ui: &mut Ui, on: bool, text: &str, swatch: Color32) -> Response {
    let galley = ui.painter().layout_no_wrap(text.into(), FontId::proportional(13.0), if on { ON_ACCENT } else { TEXT });
    let (rect, r) = ui.allocate_exact_size(vec2(galley.size().x + 36.0, 28.0), Sense::click());
    let fill = if on { ACCENT } else if r.hovered() { ui.visuals().widgets.hovered.bg_fill } else { RAISED };
    ui.painter().rect_filled(rect, 8.0, fill);
    let square = Rect::from_center_size(rect.left_center() + vec2(15.0, 0.0), Vec2::splat(14.0));
    ui.painter().rect(square, 4.0, swatch, Stroke::new(1.0, Color32::from_black_alpha(90)), StrokeKind::Outside);
    ui.painter().galley(rect.left_center() + vec2(27.0, -galley.size().y / 2.0), galley, TEXT);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Chequered band, as on a finishing line.
pub fn chequers(painter: &egui::Painter, rect: Rect, cell: f32, dark: Color32, light: Color32) {
    painter.rect_filled(rect, 0.0, light);
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    for j in 0..(rect.height() / cell).ceil() as i32 {
        for i in (j % 2..(rect.width() / cell).ceil() as i32).step_by(2) {
            painter.rect_filled(Rect::from_min_size(rect.min + vec2(i as f32, j as f32) * cell, Vec2::splat(cell)), 0.0, dark);
        }
    }
}

/// Flag on a yellow tile: one definition for the window icon and the drawn logo.
fn logo_dark(x: f32, y: f32) -> bool {
    let pole = (0.22..0.29).contains(&x) && (0.18..0.84).contains(&y);
    let flag = (0.29..0.81).contains(&x) && (0.2..0.59).contains(&y);
    pole || (flag && ((((x - 0.29) / 0.13) as i32) + (((y - 0.2) / 0.13) as i32)) % 2 == 0)
}
pub fn window_icon() -> egui::IconData {
    let n = 128;
    let mut rgba = Vec::new();
    for i in 0..n * n {
        let (x, y) = ((i % n) as f32 + 0.5, (i / n) as f32 + 0.5);
        let r = 28.0;
        let c = |v: f32| (r - v).max(v - (n as f32 - r)).max(0.0);
        let inside = (c(x).powi(2) + c(y).powi(2)).sqrt() <= r;
        let color = if logo_dark(x / n as f32, y / n as f32) { ON_ACCENT } else { ACCENT };
        rgba.extend(if inside { color.to_array() } else { [0; 4] });
    }
    egui::IconData { rgba, width: n, height: n }
}
pub fn logo(painter: &egui::Painter, min: Pos2, size: f32) {
    let at = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(min + vec2(x, y) * size, vec2(w, h) * size);
    painter.rect_filled(at(0.0, 0.0, 1.0, 1.0), size * 0.22, ACCENT);
    painter.rect_filled(at(0.22, 0.18, 0.07, 0.66), 0.0, ON_ACCENT);
    for (i, j) in (0..3).flat_map(|j| (0..4).map(move |i| (i, j))).filter(|(i, j)| (i + j) % 2 == 0) {
        painter.rect_filled(at(0.29 + 0.13 * i as f32, 0.2 + 0.13 * j as f32, 0.13, 0.13), 0.0, ON_ACCENT);
    }
}
