//! The window: what was just fixed, the user's rules, the exceptions, the keys, the settings; one screen with one action until access is given.
use crate::hook::{self, Shared};
use crate::kit::{self, *};
use crate::{bare, settings, sys, word_listed, Stats};
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Rect, RichText, Sense, Ui, UiBuilder, ViewportCommand};
use std::sync::{atomic::Ordering::Relaxed, Arc};

const TABS: [&str; 5] = ["Сейчас", "Правила", "Исключения", "Клавиши", "Настройки"];
const BAR: f32 = 84.0; // a line for the window buttons, then the tabs

pub struct App {
    sh: Arc<Shared>,
    tab: usize,
    probe: String, new_word: String,
    rule_from: String, rule_to: String, rule_error: &'static str,
    launch: bool, launch_error: String,
    shown: (u32, f64), // number of the fix on the keys and when it appeared
    shot: Option<String>, frames: u32, shot_requested: bool, hide: bool,
}

/// "3 ч 20 мин": the two largest units.
fn human(secs: u32) -> String {
    let mut left = secs;
    let parts: Vec<String> = [(604_800, "нед."), (86_400, "дн."), (3600, "ч"), (60, "мин"), (1, "с")].iter()
        .filter_map(|(size, name)| { let n = left / size; left %= size; (n > 0).then(|| format!("{n} {name}")) }).take(2).collect();
    if parts.is_empty() { "0 с".into() } else { parts.join(" ") }
}

impl App {
    /// `view` is for screenshots only: a tab name and "pause" or "access".
    pub fn new(shot: Option<String>, view: &str, hide: bool, sh: Arc<Shared>) -> Self {
        let tab = ["now", "rules", "exceptions", "keys", "settings"].iter().position(|t| view.contains(t)).unwrap_or(0);
        if shot.is_some() {
            sh.autoswitch.store(!view.contains("pause"), Relaxed);
            sh.running.store(!view.contains("access"), Relaxed);
            if !view.contains("empty") {
                for (a, b, app) in [("руддщ", "hello", "Telegram"), ("teh", "the", "Google Chrome"), ("hfcgbcfybt", "расписание", "Заметки"), ("ghbdtn", "привет", "Заметки")] { sh.record(a, b, app); }
                for (a, b) in [("РТЛ", "РЛТ"), ("спс", "спасибо"), ("SEO", "SEO")] { sh.set_rule(a, b); }
                Stats { words: 1284, chars: 9100, caps: 31, yo: 212, typos: 46 }.add_to(&sh);
            }
        }
        App { tab, launch: shot.is_none() && sys::login_item(), launch_error: String::new(), probe: String::new(), new_word: String::new(),
            rule_from: String::new(), rule_to: String::new(), rule_error: "",
            shown: (0, -10.0), shot, frames: 0, shot_requested: false, hide, sh }
    }

    fn bar(&mut self, ui: &mut Ui, rect: Rect) {
        let l = look(ui.ctx());
        let (mut x, mid) = (rect.left() + PAD - 12.0, rect.bottom() - 30.0); // the tab text, not its plate, stands on the margin
        for (i, name) in TABS.iter().enumerate() {
            let active = self.tab == i;
            let g = ui.painter().layout_no_wrap((*name).into(), medium(BODY), if active { l.field_on } else { l.on_field });
            let r = Rect::from_min_size(pos2(x, mid - 16.0), vec2(g.size().x + 24.0, 32.0));
            let resp = ui.interact(r, ui.id().with(name), Sense::click());
            let field = if self.sh.autoswitch.load(Relaxed) { l.field_on } else { l.field_pause };
            let fill = if active { l.on_field } else if resp.hovered() { l.on_field.gamma_multiply(0.16) } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(r, CornerRadius::same(8), fill);
            let g = ui.painter().layout_no_wrap((*name).into(), medium(BODY), if active { field } else { l.on_field });
            ui.painter().galley(r.center() - g.size() / 2.0, g, l.on_field);
            if resp.has_focus() { ui.painter().rect_stroke(r.expand(2.0), CornerRadius::same(10), egui::Stroke::new(2.0, l.on_field), egui::StrokeKind::Outside); }
            resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, *name));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { self.tab = i; }
            x = r.right() + 4.0;
        }
        let on = self.sh.autoswitch.load(Relaxed);
        if field_switch(ui, pos2(rect.right() - PAD, mid), on, if on { "Включено" } else { "Пауза" }) { self.sh.autoswitch.store(!on, Relaxed); }
    }

    /// The last fixed word on the keys.
    fn stage(&mut self, ui: &mut Ui, rect: Rect) {
        let l = look(ui.ctx());
        let last = self.sh.recent.lock().unwrap().front().cloned();
        let now = ui.input(|i| i.time);
        if let Some(f) = last.as_ref().filter(|f| f.number != self.shown.0) { self.shown = (f.number, if self.shot.is_some() || sys::reduce_motion() { now - 10.0 } else { now }); }
        let time = (now - self.shown.1) as f32;
        if time < 2.0 { ui.ctx().request_repaint(); }
        let inner = rect.shrink2(vec2(PAD, 0.0));
        let word = last.as_ref().map_or("привет", |f| &f.to);
        kit::paint_word(ui.painter(), l, Rect::from_min_size(inner.min + vec2(0.0, 10.0), vec2(inner.width(), 84.0)), word, time);
        let line = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 60.0), pos2(inner.right(), inner.bottom() - 24.0));
        ui.scope_builder(UiBuilder::new().max_rect(line).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            let text = match &last {
                None => "Например, напечатали ghbdtn, получили «привет»".to_string(),
                Some(f) => {
                    let out = word_listed(&self.sh.ex_words.lock().unwrap().clone(), &f.from);
                    if button(ui, if out { "Исправлять снова" } else { "Больше не исправлять" }, Kind::OnField).clicked() { self.sh.set_word_exception(bare(&f.from), !out); }
                    if out { format!("«{}» больше не меняется", f.from) } else { format!("Было «{}» · {}", f.from, f.app) }
                }
            };
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(RichText::new(text).font(regular(BODY)).color(l.on_field)).truncate()));
        });
    }

    fn now(&mut self, ui: &mut Ui) {
        let l = look(ui.ctx());
        heading(ui, "Проверьте здесь");
        ui.add_space(12.0);
        let w = ui.available_width();
        input(ui, &mut self.probe, "Напечатайте ghbdtn и пробел", "Поле для проверки", w); // the hook fixes it like any other field
        ui.add_space(32.0);
        heading(ui, "Предыдущие исправления");
        ui.add_space(8.0);
        let list: Vec<_> = self.sh.recent.lock().unwrap().iter().skip(1).cloned().collect();
        let words = self.sh.ex_words.lock().unwrap().clone();
        for f in &list {
            let (rect, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
            ui.painter().hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, l.line));
            ui.scope_builder(UiBuilder::new().max_rect(rect).id_salt(f.number).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                let out = word_listed(&words, &f.from);
                if button(ui, if out { "Исправлять снова" } else { "Не исправлять" }, Kind::Outline).clicked() { self.sh.set_word_exception(bare(&f.from), !out); }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(RichText::new(&f.from).font(regular(BODY)).color(l.soft));
                    ui.label(RichText::new("→").font(regular(BODY)).color(l.soft));
                    ui.label(RichText::new(&f.to).font(medium(BODY)));
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(&f.app).font(regular(SMALL)).color(l.soft)).truncate());
                });
            });
        }
        if list.is_empty() { note(ui, "Пока пусто. Печатайте как обычно, исправленные слова появятся здесь."); }
        ui.add_space(12.0);
        note(ui, "Список хранится только до выхода из программы и никуда не отправляется.");
        ui.add_space(32.0);
        let [words, chars, caps, yo, typos] = [&self.sh.words, &self.sh.chars, &self.sh.caps, &self.sh.yo, &self.sh.typos].map(|a| a.load(Relaxed));
        let total = words + caps + yo + typos;
        if total == 0 { return; }
        let secs = (chars as f32 * 0.7) as u32 + caps * 2 + yo * 2 + typos * 3;
        heading(ui, "Всего");
        ui.add_space(4.0);
        ui.allocate_ui_with_layout(vec2(w, 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("{}, это примерно {} набора", plural(total, "исправление", "исправления", "исправлений"), human(secs))).font(regular(BODY)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if button(ui, "Сбросить", Kind::Outline).clicked() {
                for a in [&self.sh.words, &self.sh.chars, &self.sh.caps, &self.sh.yo, &self.sh.typos] { a.store(0, Relaxed); }
            });
        });
    }

    fn rules(&mut self, ui: &mut Ui) {
        let sh = self.sh.clone();
        heading(ui, "Всегда писать так");
        ui.add_space(4.0);
        note(ui, "Правило действует в обеих раскладках: РЛТ останется РЛТ, даже если набрать его как HKN.");
        ui.add_space(16.0);
        let mut add = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let w = (ui.available_width() - 156.0) / 2.0; // the arrow, the button and the gaps;
            let a = input(ui, &mut self.rule_from, "РТЛ", "Что напечатано", w);
            ui.label(RichText::new("→").font(regular(BODY)));
            let b = input(ui, &mut self.rule_to, "РЛТ", "Как писать всегда", w);
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter)) && (a.lost_focus() || b.lost_focus());
            add = button(ui, "Добавить", Kind::Form).clicked() || enter;
            if enter { a.request_focus(); }
        });
        if add {
            // one field is enough: the word just stays itself
            let (from, to) = (self.rule_from.trim(), self.rule_to.trim());
            let (from, to) = (if from.is_empty() { to } else { from }, if to.is_empty() { from } else { to });
            self.rule_error = if from.is_empty() { "Впишите слово хотя бы в одно поле." }
                else if from.contains(char::is_whitespace) { "Слева должно быть одно слово, без пробелов." } else { "" };
            if self.rule_error.is_empty() { sh.set_rule(from, to); self.rule_from.clear(); self.rule_to.clear(); }
        }
        ui.add_space(10.0);
        if self.rule_error.is_empty() { note(ui, "Чтобы слово просто не менялось, заполните одно поле."); }
        else { let c = look(ui.ctx()).accent; ui.label(RichText::new(self.rule_error).font(regular(SMALL)).color(c)); }
        ui.add_space(32.0);
        heading(ui, "Ваши правила");
        ui.add_space(12.0);
        let rules = sh.rules.lock().unwrap().clone();
        if rules.is_empty() { note(ui, "Пока пусто"); }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for r in &rules {
                let text = if r.from == r.to { r.to.clone() } else { format!("{} → {}", r.from, r.to) };
                if chip(ui, &text) { sh.rules.lock().unwrap().retain(|x| x != r); }
            }
        });
    }

    fn settings(&mut self, ui: &mut Ui) {
        let sh = self.sh.clone();
        heading(ui, "Исправлять после пробела");
        ui.add_space(4.0);
        for (flag, title, hint) in [
            (&sh.layout, "Раскладку", "ghbdtn → привет, руддщ → hello. Букву внутри слова – сразу: Приdет → Привет"),
            (&sh.autocorrect, "Частые опечатки", "teh → the, сдесь → здесь"),
            (&sh.yofikator, "Букву ё", "еще → ещё, отчет → отчёт"),
            (&sh.double_caps, "Две заглавные в начале", "ПРивет → Привет"),
        ] { let v = flag.load(Relaxed); if row(ui, &[], title, hint, Some(v), true) { flag.store(!v, Relaxed); } }
        ui.add_space(32.0);
        heading(ui, "Программа");
        ui.add_space(4.0);
        let v = sh.sound.load(Relaxed);
        if row(ui, &[], "Звук", "Короткий сигнал, когда меняется раскладка", Some(v), true) { sh.sound.store(!v, Relaxed); }
        if row(ui, &[], "Запускать при входе в систему", "Без окна, только значок в строке меню", Some(self.launch), true) {
            self.launch_error = sys::set_login_item(!self.launch).err().map(|e| format!("Не получилось изменить автозапуск: {e}")).unwrap_or_default();
            self.launch = sys::login_item();
        }
        if !self.launch_error.is_empty() { ui.add_space(8.0); let c = look(ui.ctx()).accent; ui.label(RichText::new(&self.launch_error).font(regular(SMALL)).color(c)); }
    }

    fn keys(&mut self, ui: &mut Ui) {
        let sh = self.sh.clone();
        heading(ui, "Что делают клавиши");
        ui.add_space(4.0);
        let flip = sh.double_shift.load(Relaxed);
        for (keys, flag, title, hint, enabled) in [
            (&["[Shift]"][..], &sh.single_shift, "Сменить раскладку", "Нажмите и сразу отпустите", true),
            (&["[Shift]", "[Shift]", "или", "[Option]"], &sh.double_shift, "Перевернуть слово перед курсором", "Ближайшее слева от курсора. Вернёт и то, что исправилось зря", true),
            (&["[Shift]", "[Shift]", "или", "[Option]"], &sh.selection, "Перевернуть выделенный текст", if flip { "Слово или отдельные буквы. Если текст выделен, меняется только он" } else { "Работает вместе с предыдущим правилом" }, flip),
            (&["[Cmd]", "[Shift]", "[V]"], &sh.paste_plain, "Вставить без оформления", "Только текст, без шрифтов и цветов", true),
        ] { let v = flag.load(Relaxed); if row(ui, keys, title, hint, Some(v), enabled) { flag.store(!v, Relaxed); } }
        row(ui, &["[Shift]", "+", "[Shift]"], "Пауза и продолжение", "Левый и правый Shift вместе. Работает всегда", None, true);
    }

    fn exceptions(&mut self, ui: &mut Ui) {
        let sh = self.sh.clone();
        heading(ui, "Слова");
        ui.add_space(4.0);
        note(ui, "Останутся такими, как вы их напечатали.");
        ui.add_space(16.0);
        chips(ui, &sh.ex_words);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let r = input(ui, &mut self.new_word, "Например, nuxt", "Новое слово-исключение", 280.0);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if button(ui, "Добавить слово", Kind::Form).clicked() || enter {
                sh.set_word_exception(self.new_word.trim(), true);
                self.new_word.clear();
                if enter { r.request_focus(); }
            }
        });
        ui.add_space(40.0);
        heading(ui, "Программы");
        ui.add_space(4.0);
        note(ui, "В них Layout Flip ничего не исправляет и не слушает клавиши.");
        ui.add_space(16.0);
        chips(ui, &sh.ex_apps);
        ui.add_space(12.0);
        let popup = ui.id().with("apps");
        let r = button(ui, "Добавить программу", Kind::Form);
        if r.clicked() { ui.memory_mut(|m| m.toggle_popup(popup)); }
        egui::popup_below_widget(ui, popup, &r, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(260.0);
            let listed = sh.ex_apps.lock().unwrap().clone();
            let apps: Vec<_> = sys::running_apps().into_iter().filter(|names| !hook::is_excluded(names, &listed)).collect();
            if apps.is_empty() { note(ui, "Все открытые программы уже в списке"); }
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| for names in apps {
                if menu_item(ui, &names[0]) { sh.set_app_exception(&names, true); }
            });
        });
        ui.add_space(10.0);
        note(ui, "В списке – открытые программы. Если нужной нет, запустите её.");
    }

    /// One screen, one action; it goes away by itself when access is given.
    fn access(&mut self, ui: &mut Ui) {
        let l = look(ui.ctx());
        let inner = ui.max_rect().shrink2(vec2(PAD + 8.0, 0.0));
        ui.painter().rect_filled(ui.max_rect(), CornerRadius::ZERO, l.field_wait);
        kit::paint_word(ui.painter(), l, Rect::from_min_size(inner.min + vec2(0.0, 92.0), vec2(inner.width(), 84.0)), "привет", 0.0);
        ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_max(inner.min + vec2(0.0, 216.0), inner.max)), |ui| {
            ui.set_max_width(520.0);
            let say = |ui: &mut Ui, text: &str, font, color| { ui.add(egui::Label::new(RichText::new(text).font(font).color(color)).wrap()); };
            say(ui, "Осталось дать доступ", bold(TITLE), l.on_field);
            ui.add_space(12.0);
            say(ui, "Чтобы исправлять слова в других программах, macOS просит включить Layout Flip в «Универсальном доступе». Набранное никуда не отправляется.", regular(BODY), l.on_field);
            ui.add_space(24.0);
            if button(ui, "Открыть настройки доступа", Kind::FieldMain).clicked() { hook::open_access_settings(); }
            ui.add_space(24.0);
            say(ui, "Включите там Layout Flip, и это окно само переключится на работу.", regular(BODY), l.on_field);
            ui.add_space(8.0);
            say(ui, "Уже включено, но не работает? Удалите Layout Flip из списка кнопкой «–» и добавьте снова кнопкой «+».", regular(SMALL), Color32::from_gray(0xB8));
        });
    }
}

fn chips(ui: &mut Ui, list: &std::sync::Mutex<Vec<String>>) {
    let items = list.lock().unwrap().clone();
    if items.is_empty() { note(ui, "Пока пусто"); return; }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for w in &items { if chip(ui, w) { list.lock().unwrap().retain(|x| x != w); } }
    });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        // eframe shows the window only after the first frame, so an earlier hide would be undone
        if self.hide && self.frames > 0 { self.hide = false; sys::hide_app(); }
        if self.hide { self.frames += 1; ctx.request_repaint(); }
        #[cfg(target_os = "macos")]
        if self.shot.is_none() {
            crate::tray::refresh(&self.sh);
            // the red button only puts the window away; Quit is in the menu bar
            if ctx.input(|i| i.viewport().close_requested()) { ctx.send_viewport_cmd(ViewportCommand::CancelClose); sys::hide_app(); }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));

        let l = look(ctx);
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(l.bg)).show(ctx, |ui| {
            let full = ui.max_rect();
            let bar = Rect::from_min_size(full.min, vec2(full.width(), BAR));
            // the title bar is ours, so moving the window by it is too. The click sense matters: with drag alone
            // the move starts on the press and swallows clicks on the tabs
            if ui.interact(bar, ui.id().with("title"), Sense::click_and_drag()).drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
            if !self.sh.running.load(Relaxed) { self.access(ui); return; }
            let quick = if self.shot.is_some() || sys::reduce_motion() { 0.0 } else { 0.16 };
            let color = l.field_pause.lerp_to_gamma(l.field_on, ctx.animate_bool_with_time(ui.id().with("on"), self.sh.autoswitch.load(Relaxed), quick));
            let height = BAR + 166.0 * ctx.animate_bool_with_time(ui.id().with("stage"), self.tab == 0, quick);
            let field = Rect::from_min_size(full.min, vec2(full.width(), height));
            ui.painter().rect_filled(field, CornerRadius::ZERO, color);
            self.bar(ui, bar);
            if height >= BAR + 165.0 { self.stage(ui, Rect::from_min_max(bar.left_bottom(), field.max)); }
            ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_max(field.left_bottom(), full.max)), |ui| {
                egui::ScrollArea::vertical().id_salt(self.tab).auto_shrink(false).show(ui, |ui| {
                    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(PAD as i8, 28)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match self.tab { 0 => self.now(ui), 1 => self.rules(ui), 2 => self.exceptions(ui), 3 => self.keys(ui), _ => self.settings(ui) }
                    });
                });
            });
        });
        self.screenshot(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.shot.is_none() { settings::save(&self.sh); }
    }
}

impl App {
    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = &self.shot else { return };
        self.frames += 1;
        ctx.request_repaint();
        if self.frames == 60 && !self.shot_requested {
            self.shot_requested = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let image = ctx.input(|i| i.events.iter().find_map(|e| match e { egui::Event::Screenshot { image, .. } => Some(image.clone()), _ => None }));
        if let Some(img) = image {
            let raw: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
            if let Some(b) = image::RgbaImage::from_raw(img.size[0] as u32, img.size[1] as u32, raw) { let _ = b.save(path); }
            std::process::exit(0);
        }
        if self.frames > 600 { std::process::exit(1); }
    }
}

#[test]
fn time_saved() {
    for (s, want) in [(0, "0 с"), (59, "59 с"), (3900, "1 ч 5 мин"), (90_000, "1 дн. 1 ч"), (1_209_600, "2 нед.")] { assert_eq!(human(s), want); }
}
