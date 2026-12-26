//! Look of the window: tokens, type and the controls every screen is built from.
//! The idea is a Russian keyboard: white keys, black Latin letters, vermilion Cyrillic ones.
use crate::{en_to_ru, is_en, is_ru, ru_to_en, LETTER_KEYS};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Theme, Ui, Vec2, WidgetInfo, WidgetType};
use std::sync::Arc;

pub struct Look {
    pub bg: Color32, pub ink: Color32, pub soft: Color32, pub line: Color32,
    pub edge: Color32,   // outline of inputs, track of a switch that is off
    pub hover: Color32,
    pub accent: Color32,
    pub field_on: Color32, pub field_pause: Color32, pub field_wait: Color32, pub on_field: Color32,
    pub cap: Color32, pub cap_side: Color32, pub cap_ink: Color32, pub cap_ru: Color32, pub cap_pale: Color32,
}
const fn c(hex: u32) -> Color32 { Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8) }
pub const LIGHT: Look = Look {
    bg: c(0xFFFFFF), ink: c(0x16171A), soft: c(0x5C5F66), line: c(0xE4E4E2), edge: c(0x85888F), hover: c(0xF3F3F1),
    accent: c(0xD8370F),
    field_on: c(0xD8370F), field_pause: c(0x5F636B), field_wait: c(0x16171A), on_field: c(0xFFFFFF),
    cap: c(0xFFFFFF), cap_side: c(0xBFC1C6), cap_ink: c(0x16171A), cap_ru: c(0xD8370F), cap_pale: c(0x85888F),
};
pub const DARK: Look = Look {
    bg: c(0x17181A), ink: c(0xF3F3F1), soft: c(0xA9ACB3), line: c(0x2D2F33), edge: c(0x7D8189), hover: c(0x222428),
    accent: c(0xFF6B42),
    field_on: c(0xCB330D), field_pause: c(0x44474E), field_wait: c(0x26282C), on_field: c(0xFFFFFF),
    cap: c(0x303338), cap_side: c(0x0A0B0C), cap_ink: c(0xF3F3F1), cap_ru: c(0xFF7A55), cap_pale: c(0x868A92),
};
pub fn look(ctx: &egui::Context) -> &'static Look { if ctx.theme() == Theme::Dark { &DARK } else { &LIGHT } }

pub const SMALL: f32 = 13.0;
pub const BODY: f32 = 15.0;
pub const HEAD: f32 = 19.0;
pub const TITLE: f32 = 32.0;
pub const PAD: f32 = 32.0; // side margin of every screen
pub fn regular(size: f32) -> FontId { FontId::proportional(size) }
pub fn medium(size: f32) -> FontId { FontId::new(size, FontFamily::Name("medium".into())) }
pub fn bold(size: f32) -> FontId { FontId::new(size, FontFamily::Name("bold".into())) }

/// Fonts and the colours of the stock egui parts (text cursor, scroll bar, popups) for both themes.
pub fn setup(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    let spare = f.families[&FontFamily::Proportional].clone(); // glyphs Golos lacks, such as a Greek app name
    for (family, name, bytes) in [
        (FontFamily::Proportional, "golos", &include_bytes!("../assets/Golos-Regular.ttf")[..]),
        (FontFamily::Name("medium".into()), "golos-medium", &include_bytes!("../assets/Golos-Medium.ttf")[..]),
        (FontFamily::Name("bold".into()), "golos-bold", &include_bytes!("../assets/Golos-Bold.ttf")[..]),
    ] {
        f.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
        f.families.insert(family, std::iter::once(name.to_string()).chain(spare.iter().cloned()).collect());
    }
    ctx.set_fonts(f);
    for (theme, l) in [(Theme::Light, &LIGHT), (Theme::Dark, &DARK)] {
        ctx.style_mut_of(theme, |s| {
            let v = &mut s.visuals;
            (v.panel_fill, v.window_fill, v.extreme_bg_color) = (l.bg, l.bg, l.bg);
            v.override_text_color = Some(l.ink);
            v.window_stroke = Stroke::new(1.0, l.line);
            v.window_corner_radius = CornerRadius::same(10);
            v.menu_corner_radius = CornerRadius::same(10);
            v.selection.bg_fill = l.accent.gamma_multiply(0.3);
            v.selection.stroke = Stroke::new(1.0, l.ink);
            v.text_cursor.stroke = Stroke::new(2.0, l.accent);
            s.spacing.item_spacing = vec2(8.0, 0.0);
            s.spacing.scroll.floating = true;
        });
    }
}

fn ring(ui: &Ui, r: &Response, rect: Rect, radius: u8, color: Color32) {
    if r.has_focus() { ui.painter().rect_stroke(rect.expand(3.0), CornerRadius::same(radius + 3), Stroke::new(2.0, color), StrokeKind::Outside); }
}

pub fn heading(ui: &mut Ui, text: &str) { ui.label(egui::RichText::new(text).font(bold(HEAD))); }
pub fn note(ui: &mut Ui, text: impl Into<String>) {
    let color = look(ui.ctx()).soft;
    ui.add(egui::Label::new(egui::RichText::new(text).font(regular(SMALL)).color(color)).wrap());
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind { Outline, Form, OnField, FieldMain }
pub fn button(ui: &mut Ui, text: &str, kind: Kind) -> Response {
    let l = look(ui.ctx());
    let big = matches!(kind, Kind::FieldMain | Kind::Form); // Form stands next to an input
    let galley = ui.painter().layout_no_wrap(text.into(), medium(if big { BODY } else { SMALL }), Color32::PLACEHOLDER);
    let (rect, r) = ui.allocate_exact_size(vec2(galley.size().x + if big { 36.0 } else { 24.0 }, if big { 44.0 } else { 32.0 }), Sense::click());
    let (fill, line, color) = match (kind, r.hovered() || r.is_pointer_button_down_on()) {
        (Kind::Outline | Kind::Form, h) => (if h { l.hover } else { l.bg }, l.edge, l.ink),
        (Kind::OnField, h) => (l.on_field.gamma_multiply(if h { 0.16 } else { 0.0 }), l.on_field, l.on_field),
        (Kind::FieldMain, h) => (if h { l.on_field.gamma_multiply(0.9) } else { l.on_field }, Color32::TRANSPARENT, LIGHT.ink),
    };
    let radius = if big { 10 } else { 8 };
    ui.painter().rect(rect, CornerRadius::same(radius), fill, Stroke::new(1.0, line), StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    ring(ui, &r, rect, radius, if matches!(kind, Kind::OnField | Kind::FieldMain) { l.on_field } else { l.accent });
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, text));
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Track and knob; `t` runs from 0 (off) to 1 (on).
fn paint_switch(p: &Painter, rect: Rect, t: f32, off: Color32, on: Color32, knob: (Color32, Color32)) {
    p.rect_filled(rect, CornerRadius::same(12), off.lerp_to_gamma(on, t));
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
    p.circle_filled(pos2(x, rect.center().y), 9.0, knob.0.lerp_to_gamma(knob.1, t));
}
const SWITCH: Vec2 = vec2(42.0, 24.0);

/// The main switch in the coloured header, with its state in words.
pub fn field_switch(ui: &mut Ui, right: Pos2, on: bool, words: &str) -> bool {
    let l = look(ui.ctx());
    let g = ui.painter().layout_no_wrap(words.into(), medium(BODY), l.on_field);
    let rect = Rect::from_min_max(pos2(right.x - SWITCH.x - 10.0 - g.size().x, right.y - 16.0), pos2(right.x, right.y + 16.0));
    let r = ui.interact(rect, ui.id().with("main"), Sense::click());
    let t = ui.ctx().animate_bool_with_time(r.id, on, 0.12);
    ui.painter().galley(pos2(rect.left(), rect.center().y - g.size().y / 2.0), g, l.on_field);
    let track = Rect::from_min_size(pos2(right.x - SWITCH.x, right.y - SWITCH.y / 2.0), SWITCH);
    let field = l.field_pause.lerp_to_gamma(l.field_on, t);
    ui.painter().rect_stroke(track, CornerRadius::same(12), Stroke::new(1.5, l.on_field), StrokeKind::Inside);
    paint_switch(ui.painter(), track, t, Color32::TRANSPARENT, l.on_field, (l.on_field, field));
    ring(ui, &r, rect.expand2(vec2(4.0, 0.0)), 8, l.on_field);
    r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, "Исправлять автоматически"));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// One setting: keys on the left (if any), what it does, an example, a switch. The whole row is the target.
pub fn row(ui: &mut Ui, keys: &[&str], title: &str, hint: &str, on: Option<bool>, enabled: bool) -> bool {
    let l = look(ui.ctx());
    let lead = if keys.is_empty() { 0.0 } else { 218.0 };
    let width = ui.available_width();
    let text_w = width - lead - if on.is_some() { SWITCH.x + 24.0 } else { 0.0 };
    let (ink, soft) = if enabled { (l.ink, l.soft) } else { (l.soft, l.soft) };
    let head = ui.painter().layout(title.into(), medium(BODY), ink, text_w);
    let body = ui.painter().layout(hint.into(), regular(SMALL), soft, text_w);
    let text_h = head.size().y + 3.0 + body.size().y;
    let (rect, r) = ui.allocate_exact_size(vec2(width, text_h.max(34.0) + 24.0), if on.is_some() && enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    if r.hovered() && on.is_some() && enabled { p.rect_filled(rect.expand2(vec2(12.0, 0.0)), CornerRadius::same(8), l.hover); }
    p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, l.line));
    if !keys.is_empty() { paint_keys(p, l, rect.left_center(), keys); }
    let top = pos2(rect.left() + lead, rect.center().y - text_h / 2.0);
    let head_h = head.size().y;
    p.galley(top, head, ink);
    p.galley(top + vec2(0.0, head_h + 3.0), body, soft);
    let Some(on) = on else { return false };
    let t = ui.ctx().animate_bool_with_time(r.id, on, 0.12);
    let track = Rect::from_center_size(rect.right_center() - vec2(SWITCH.x / 2.0, 0.0), SWITCH);
    let fade = |c: Color32| if enabled { c } else { c.gamma_multiply(0.4) };
    paint_switch(ui.painter(), track, t, fade(l.edge), fade(l.accent), (l.bg, l.bg));
    ring(ui, &r, rect.shrink2(vec2(0.0, 4.0)), 6, l.accent);
    r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, on, title));
    if enabled { r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() } else { false }
}

/// "[Shift]" becomes a key, anything else stays text.
fn paint_keys(p: &Painter, l: &Look, left: Pos2, keys: &[&str]) {
    let mut x = left.x;
    for k in keys {
        let name = k.trim_matches(['[', ']']);
        let is_key = name != *k;
        let g = p.layout_no_wrap(name.into(), if is_key { medium(SMALL) } else { regular(SMALL) }, if is_key { l.cap_ink } else { l.soft });
        let w = g.size().x + if is_key { 20.0 } else { 0.0 };
        if is_key { paint_cap(p, l, Rect::from_min_size(pos2(x, left.y - 17.0), vec2(w, 34.0)), 0.0); }
        p.galley(pos2(x + (w - g.size().x) / 2.0, left.y - g.size().y / 2.0 - if is_key { 1.5 } else { 0.0 }), g, l.ink);
        x += w + 6.0;
    }
}
/// A key: its side, then the lit top. `press` from 0 to 1 pushes the top down. Returns the top.
fn paint_cap(p: &Painter, l: &Look, rect: Rect, press: f32) -> Rect {
    let radius = (rect.height() * 0.17).clamp(5.0, 11.0);
    let depth = rect.height() * 0.1;
    let down = depth * 0.8 * press;
    p.rect_filled(Rect::from_min_max(rect.min + vec2(0.0, down), rect.max), CornerRadius::same(radius as u8), l.cap_side);
    let rim = (rect.height() * 0.035).max(1.0);
    let top = Rect::from_min_max(rect.min + vec2(rim, rim + down), pos2(rect.max.x - rim, rect.max.y - depth - rim + down));
    p.rect_filled(top, CornerRadius::same((radius - rim) as u8), l.cap);
    top
}

/// The word on keys that carry both letters, as on a real Russian keyboard. The letters of the script it is in are lit.
/// `time` is seconds since the word was fixed: each key goes down in turn and comes up in the other layout.
pub fn paint_word(p: &Painter, l: &Look, area: Rect, word: &str, time: f32) {
    let n = word.chars().count().max(1) as f32;
    let gap = 6.0;
    let size = ((area.width() - gap * (n - 1.0)) / n).min(area.height()).min(76.0);
    if size < 24.0 { // too long for keys
        let g = p.layout(word.into(), bold(TITLE), l.on_field, area.width());
        p.galley(area.left_center() - vec2(0.0, g.size().y / 2.0), g, l.on_field);
        return;
    }
    let to_ru = word.chars().any(is_ru);
    for (i, ch) in word.chars().enumerate() {
        let t = ((time - i as f32 * 0.05) / 0.26).clamp(0.0, 1.0);
        let rect = Rect::from_min_size(area.left_center() + vec2(i as f32 * (size + gap), -size / 2.0), Vec2::splat(size));
        let top = paint_cap(p, l, rect, (t * std::f32::consts::PI).sin());
        let ru_lit = to_ru == (t >= 0.5);
        let up = |c: char| c.to_uppercase().collect::<String>();
        let (en, ru) = if is_ru(ch) { (Some(ru_to_en(ch)), Some(ch)) } else if is_en(ch) || LETTER_KEYS.contains(ch) { (Some(ch), Some(en_to_ru(ch))) } else { (Some(ch), None) };
        let (inset, font) = (size * 0.13, size * 0.34);
        if let Some(c) = en { p.text(top.left_top() + vec2(inset, inset * 0.45), Align2::LEFT_TOP, up(c), bold(font), if ru_lit && ru.is_some() { l.cap_pale } else { l.cap_ink }); }
        if let Some(c) = ru { p.text(top.right_bottom() - vec2(inset, inset * 0.35), Align2::RIGHT_BOTTOM, up(c), bold(font), if ru_lit { l.cap_ru } else { l.cap_pale }); }
    }
}

/// A word or an app that can be taken off the list.
pub fn chip(ui: &mut Ui, text: &str) -> bool {
    let l = look(ui.ctx());
    let g = ui.painter().layout_no_wrap(text.into(), medium(BODY), l.ink);
    let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + 50.0, 36.0), Sense::click());
    ui.painter().rect(rect, CornerRadius::same(8), if r.hovered() { l.hover } else { l.bg }, Stroke::new(1.0, l.edge), StrokeKind::Inside);
    ui.painter().galley(pos2(rect.left() + 14.0, rect.center().y - g.size().y / 2.0), g, l.ink);
    let x = rect.right_center() - vec2(18.0, 0.0);
    let s = Stroke::new(1.75, if r.hovered() { l.accent } else { l.soft });
    for d in [vec2(4.5, 4.5), vec2(4.5, -4.5)] { ui.painter().line_segment([x - d, x + d], s); }
    ring(ui, &r, rect, 8, l.accent);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("Убрать «{text}»")));
    r.on_hover_text("Убрать из списка").clicked()
}

pub fn menu_item(ui: &mut Ui, text: &str) -> bool {
    let l = look(ui.ctx());
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    if r.hovered() { ui.painter().rect_filled(rect, CornerRadius::same(6), l.hover); }
    ui.painter().with_clip_rect(rect).text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, text, regular(BODY), l.ink);
    ring(ui, &r, rect.shrink(4.0), 4, l.accent);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, text));
    r.clicked()
}

pub fn input(ui: &mut Ui, text: &mut String, hint: &str, label: &str, width: f32) -> Response {
    let l = look(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(width, 44.0), Sense::hover());
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(14.0, 4.0))).layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)));
    let r = inner.add(egui::TextEdit::singleline(text).font(regular(BODY)).frame(false).vertical_align(egui::Align::Center)
        .hint_text(egui::RichText::new(hint).font(regular(BODY)).color(l.soft)));
    let line = if r.has_focus() { Stroke::new(2.0, l.accent) } else { Stroke::new(1.0, l.edge) };
    ui.painter().rect_stroke(rect, CornerRadius::same(10), line, StrokeKind::Inside);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, label));
    r
}

/// "1 слово, 2 слова, 5 слов"
pub fn plural(n: u32, one: &str, few: &str, many: &str) -> String {
    let form = match (n % 10, n % 100) { (_, 11..=14) => many, (1, _) => one, (2..=4, _) => few, _ => many };
    let digits = n.to_string();
    let grouped: Vec<&str> = digits.as_bytes().rchunks(3).rev().map(|b| std::str::from_utf8(b).unwrap()).collect();
    format!("{} {form}", grouped.join("\u{a0}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| { let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }; 0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b()) };
        let (x, y) = (lum(a) + 0.05, lum(b) + 0.05);
        if x > y { x / y } else { y / x }
    }
    #[test]
    fn colours_are_readable() {
        for (theme, l) in [("light", &LIGHT), ("dark", &DARK)] {
            for (what, a, b, min) in [("ink", l.ink, l.bg, 7.0), ("soft", l.soft, l.bg, 4.5), ("soft on hover", l.soft, l.hover, 4.5), ("accent", l.accent, l.bg, 4.5),
                ("edge", l.edge, l.bg, 3.0), ("edge on hover", l.edge, l.hover, 3.0), ("field on", l.on_field, l.field_on, 4.5), ("field pause", l.on_field, l.field_pause, 4.5), ("field wait", l.on_field, l.field_wait, 4.5),
                ("active tab", l.field_on, l.on_field, 4.5), ("cap latin", l.cap_ink, l.cap, 4.5), ("cap cyrillic", l.cap_ru, l.cap, 4.5), ("cap pale", l.cap_pale, l.cap, 3.0)] {
                assert!(contrast(a, b) >= min, "{theme} {what}: {:.2} < {min}", contrast(a, b));
            }
        }
    }
    /// Signs missing from the fonts are drawn as empty boxes.
    #[test]
    fn every_sign_in_the_texts_has_a_glyph() {
        let ctx = egui::Context::default();
        setup(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            for ch in [include_str!("ui.rs"), include_str!("kit.rs")].concat().chars().filter(|c| !c.is_ascii() && !c.is_whitespace()) {
                for f in [regular(BODY), medium(BODY), bold(BODY)] { assert!(ctx.fonts(|x| x.has_glyph(&f, ch)), "no glyph for {ch}"); }
            }
        });
    }
    #[test]
    fn plurals() {
        for (n, want) in [(1, "1 слово"), (3, "3 слова"), (11, "11 слов"), (21, "21 слово"), (112, "112 слов"), (1284, "1\u{a0}284 слова")] { assert_eq!(plural(n, "слово", "слова", "слов"), want); }
    }
}
