mod hook;
mod kit;
mod settings;
mod ui;
#[cfg(target_os = "macos")]
mod sys;
#[cfg(target_os = "macos")]
mod tray;
#[cfg(not(target_os = "macos"))]
mod sys { // no dictionary or system services: only the bigram heuristic works
    pub fn known(_: &str, _: bool) -> bool { false }
    pub fn hide_app() {}
    pub fn reduce_motion() -> bool { false }
    pub fn running_apps() -> Vec<Vec<String>> { vec![] }
    pub fn login_item() -> bool { false }
    pub fn set_login_item(_: bool) -> std::io::Result<()> { Err(std::io::Error::other("macOS only")) }
}
use eframe::egui;
use std::sync::{Arc, atomic::Ordering::Relaxed};

// Key by key: "ABC" against Apple's "Russian" (ё on the \ key, comma on Shift+6).
// shortcut: "Russian – PC" has these signs elsewhere; read the tables with UCKeyTranslate when that layout is needed
const EN: &str = "qwertyuiop[]asdfghjkl;'\\zxcvbnm,.QWERTYUIOP{}ASDFGHJKL:\"|ZXCVBNM<>`~@#$%^&*";
const RU: &str = "йцукенгшщзхъфывапролджэёячсмитьбюЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЁЯЧСМИТЬБЮ][\"№%:,.;";

fn en_to_ru(c: char) -> char {
    EN.chars().position(|x| x == c).and_then(|i| RU.chars().nth(i)).unwrap_or(c)
}
fn ru_to_en(c: char) -> char {
    RU.chars().position(|x| x == c).and_then(|i| EN.chars().nth(i)).unwrap_or(c)
}
fn is_ru(c: char) -> bool {
    ('а'..='я').contains(&c.to_lowercase().next().unwrap_or(' ')) || c.to_lowercase().next() == Some('ё')
}
fn is_en(c: char) -> bool {
    c.is_ascii_alphabetic()
}
/// Switch text to the other layout: Latin letters -> Cyrillic and back.
pub fn flip(s: &str) -> String {
    let ru = s.chars().filter(|c| is_ru(*c)).count();
    let en = s.chars().filter(|c| is_en(*c)).count();
    if ru > en { s.chars().map(ru_to_en).collect() } else { s.chars().map(en_to_ru).collect() }
}

const RU_BI: &[&str] = &["ст","но","то","на","ен","ов","ни","ра","во","ко","по","ре","ан","ер","ка","ор","ла","ти","ол","ль","пр","об","ат","ит","ал","ос","ет","те","се","ин","ед","ри","ив","ве","ну","уж","жн","ой","ак","ск","кл","ад","дк","ке","ое","ва","не","ом","ог","го","ам","ма","им","ми","ем","ме","ым","ыв","вы","ты","ту","ут","пе","ир","ие","ия","ые","ых","ий","ей","ее","ещ","ще","мп","пи","ил","ят","тр","ру","ус","су","ян","ро","до","од","де","дн","да","ач","чт","че","ют","бр","ба","аб","бо","эт","ло","ую","ыл","лы","ят","ог","ст","ль","ог","ою","ую","юч","чи","ли","ил","зн","аз","за","ем","ча","пр","ов","ыт","ум","му"];
const EN_BI: &[&str] = &["th","he","in","er","an","re","on","at","en","nd","ti","es","or","te","of","ed","is","it","al","ar","st","to","nt","ng","se","ha","as","ou","io","le","ve","co","me","de","hi","ri","ro","ic","ne","ea","ra","ce","li","ch","ll","be","ma","si","om","ur"];

fn score(word: &str, table: &[&str]) -> i32 {
    let cs: Vec<char> = word.to_lowercase().chars().collect();
    cs.windows(2).filter(|w| table.contains(&w.iter().collect::<String>().as_str())).count() as i32
}
/// Signs that are letters on the Russian layout: х ъ ж э ё б ю.
const LETTER_KEYS: &str = "[];'\\,.{}:\"|<>";
/// Heuristic (estimated) for words no dictionary knows: is this one typed in the wrong layout?
fn looks_wrong(word: &str) -> bool {
    if word.chars().filter(|c| c.is_alphabetic()).count() < 3 { return false; }
    let flipped = flip(word);
    if !has_ru(word) {
        let (ru, en) = (score(&flipped, RU_BI), score(word, EN_BI));
        ru > en && (en == 0 || ru >= 2)
    } else {
        let (en, ru) = (score(&flipped, EN_BI), score(word, RU_BI));
        en >= 2 && en > ru && (ru == 0 || en - ru >= 2)
    }
}

// The system dictionary accepts any two letters, so short words are listed here.
const RU_SHORT: &str = "не на он но по то из за мы вы ты же от до бы да ни ли об со ко во ну их ей ее её им ум уж эх ох ух ой эй ай";
const EN_SHORT: &str = "is of to in on it we he me my so no do go up us an at as or if be by ok am hi oh vs kb id tv pc ui ux ai ip js pr qa";
/// Not in the English dictionary, but usual in work texts; their Russian twins look like words (ctr – сек, csv – сым).
const EN_EXTRA: &str = "npm svg csv vpn cdn crm erp kpi roi ctr cpc cpm cpa cpl cro ltv utm ssl ssh dns src href div css sku b2b";
/// In a dictionary, yet almost always the other word: tot – еще, еру – the, иге – but, зге – put, фиду – able, relf – куда.
const RARE: &str = "tot relf еру иге зге фиду";

fn listed(list: &str, w: &str) -> bool { list.split(' ').any(|x| x == w) }
/// Is this a real word of the language? Signs inside an English "word" mean that it is not one (ye;yj).
fn is_word(w: &str, ru: bool) -> bool {
    let n = w.chars().count();
    if n < 2 || listed(RARE, w) { false }
    else if n == 2 { listed(if ru { RU_SHORT } else { EN_SHORT }, w) }
    else if ru { sys::known(w, true) }
    else { !w.contains(|c| c != '\'' && LETTER_KEYS.contains(c)) && (listed(EN_EXTRA, w) || sys::known(w, false)) }
}
fn bare(w: &str) -> &str { w.trim_matches(|c: char| !c.is_alphabetic()) }

/// The letter `c` between two letters of the other layout, moved to their layout: и d е – в.
fn between(left: char, c: char, right: char) -> Option<char> {
    let n = if is_ru(left) && is_ru(right) && is_en(c) { en_to_ru(c) } else if is_en(left) && is_en(right) && is_ru(c) { ru_to_en(c) } else { return None };
    n.is_alphabetic().then_some(n)
}
/// What a key pressed inside a word should give, when the layout is not the one of the word.
/// `ru_layout`: a comma from the Russian layout is a comma, the same sign from the English one may be the letter б.
pub fn inside(head: &str, c: char, tail: &str, ru_layout: bool) -> Option<char> {
    let (left, right) = (head.chars().last()?, tail.chars().next()?);
    if let Some(n) = between(left, c, right) { return Some(n); }
    if ru_layout || !is_ru(left) || !is_ru(right) || !LETTER_KEYS.contains(c) { return None; }
    let n = en_to_ru(c); // the sign may be meant as a sign: only a real word makes it a letter
    is_word(&bare(&format!("{head}{n}{tail}")).to_lowercase(), true).then_some(n)
}
/// A finished word with single letters of the other layout inside: Приdет – Привет.
fn mend(w: &str) -> Option<String> {
    let mut cs: Vec<char> = w.chars().collect();
    for i in 1..cs.len().saturating_sub(1) { if let Some(n) = between(cs[i - 1], cs[i], cs[i + 1]) { cs[i] = n; } }
    (!(cs.iter().any(|c| is_ru(*c)) && cs.iter().any(|c| is_en(*c)))).then(|| cs.iter().collect())
}

/// The token in the other layout if it was typed in the wrong one.
/// Order: a real word as typed stays; a real word in the other layout wins; bigrams decide for the rest.
fn detect(w: &str, ru_ctx: bool) -> Option<String> {
    let ru = has_ru(w);
    if ru && w.chars().any(is_en) { return mend(w); }
    let letter = |c: char| c == '-' || if ru { is_ru(c) } else { is_en(c) || LETTER_KEYS.contains(c) };
    let body = w.trim_matches(|c| !letter(c));
    let core = bare(body);
    if core.is_empty() || !body.chars().all(letter) { return None; }
    let key = if ru { ru_to_en } else { en_to_ru };
    // only `part` holds letters; around it a sign follows its key (^ is a comma) unless that key is a letter
    let switch = |part: &str| {
        let i = w.find(part).unwrap_or(0);
        let sign = |c: char| if ru || key(c).is_alphabetic() { c } else { key(c) };
        w[..i].chars().map(sign).chain(part.chars().map(key)).chain(w[i + part.len()..].chars().map(sign)).collect::<String>()
    };
    if core.chars().count() == 1 && core == body { return (ru_ctx && "dcrzbjef".contains(core)).then(|| switch(core)); }
    if is_word(&core.to_lowercase(), ru) { return None; }
    let no_tail = body.trim_end_matches(|c: char| !c.is_alphabetic());
    let parts = [body, no_tail, core];
    let real = |p: &&str| is_word(&bare(&p.chars().map(key).collect::<String>()).to_lowercase(), !ru);
    if let Some(p) = parts.into_iter().find(|p| real(p)) { return Some(switch(p)); }
    // addresses, code, names with a dash, abbreviations (CTA): never guess
    let caps = !ru && !core.chars().any(|c| c.is_lowercase());
    if caps || core.contains(|c| "-.:<>{}|\"\\".contains(c)) || !w.chars().all(|c| letter(c) || "!?()".contains(c)) { return None; }
    parts.into_iter().find(|p| looks_wrong(p)).map(switch)
}

fn fix_double_caps(w: &str) -> String {
    let cs: Vec<char> = w.chars().collect();
    let plural = cs.len() == 3 && cs[2] == 's'; // PCs, IDs
    if cs.len() >= 3 && !plural && cs[0].is_uppercase() && cs[1].is_uppercase() && cs[2..].iter().all(|c| c.is_lowercase()) {
        let mut o = String::new();
        o.push(cs[0]);
        o.extend(cs[1..].iter().flat_map(|c| c.to_lowercase()));
        o
    } else { w.to_string() }
}
const YO: &[(&str, &str)] = &[("еще","ещё"),("идем","идём"),("мое","моё"),("твое","твоё"),("ее","её"),("почему-то","почему-то"),("пришел","пришёл"),("ушел","ушёл"),("нашел","нашёл"),("зеленый","зелёный"),("черный","чёрный"),("елка","ёлка"),("учет","учёт"),("отчет","отчёт"),("счет","счёт")];
const TYPOS: &[(&str, &str)] = &[("teh","the"),("recieve","receive"),("adress","address"),("пожалуйста","пожалуйста"),("щас","сейчас"),("сдесь","здесь"),("чтоб","чтобы")];

fn map_case(src: &str, to: &str) -> String {
    if src.chars().next().map_or(false, |c| c.is_uppercase()) {
        let mut c = to.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    } else { to.to_string() }
}

/// The user's own rule: `from` always becomes `to`, whichever layout either was typed in. Equal words: the word just stays itself.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Rule { pub from: String, pub to: String }
impl Rule {
    /// A small-letter rule follows the case of the typed word; a rule with capitals is written exactly as it is.
    fn write(&self, typed: &str) -> String {
        if self.to.chars().any(char::is_uppercase) { return self.to.clone(); }
        if typed.chars().filter(|c| c.is_alphabetic()).count() > 1 && !typed.chars().any(char::is_lowercase) { return self.to.to_uppercase(); }
        map_case(typed, &self.to)
    }
}
/// The token rewritten by a rule. Signs around the word stay, but a sign key may be a letter of the word (k.,k. – люблю),
/// so the token is tried with all of its signs first.
fn by_rule(w: &str, rules: &[Rule]) -> Option<String> {
    if rules.is_empty() { return None; }
    let typed: Vec<char> = w.chars().collect();
    let ru = has_ru(w);
    let keys: Vec<char> = typed.iter().map(|c| if ru { ru_to_en(*c) } else { en_to_ru(*c) }).collect();
    let find = |part: &str| {
        let low = part.to_lowercase();
        rules.iter().find(|r| r.from.to_lowercase() == low).or_else(|| rules.iter().find(|r| r.to.to_lowercase() == low))
    };
    let n = typed.len();
    for flipped in [false, true] {
        if flipped && is_word(&bare(w).to_lowercase(), ru) { break; } // a rule for tot must not eat a real еще
        let word = if flipped { &keys } else { &typed };
        let sign = |i: usize| !typed[i].is_alphabetic() || flipped && !keys[i].is_alphabetic();
        // outside the word a flipped token keeps a typed sign, unless its key is a sign in the other layout as well (^ is a comma)
        let around = |i: usize| if flipped && (typed[i].is_alphabetic() || !ru && !keys[i].is_alphabetic()) { keys[i] } else { typed[i] };
        for a in 0..n {
            for b in (a + 1..=n).rev() {
                let part: String = word[a..b].iter().collect();
                if let Some(r) = find(&part) {
                    return Some((0..a).map(around).chain(r.write(&part).chars()).chain((b..n).map(around)).collect());
                }
                if !sign(b - 1) { break; }
            }
            if !sign(a) { break; }
        }
    }
    None
}

#[derive(Default, Clone)]
pub struct Stats { pub words: u32, pub chars: u32, pub caps: u32, pub yo: u32, pub typos: u32 }
impl Stats {
    pub fn add_to(&self, s: &hook::Shared) {
        for (a, n) in [(&s.words, self.words), (&s.chars, self.chars), (&s.caps, self.caps), (&s.yo, self.yo), (&s.typos, self.typos)] { a.fetch_add(n, Relaxed); }
    }
}

#[derive(Default, Clone)]
pub struct Cfg { pub autoswitch: bool, pub autocorrect: bool, pub yofikator: bool, pub double_caps: bool, pub ex_words: Vec<String>, pub rules: Vec<Rule>, pub ru_ctx: bool }
impl Cfg {
    pub fn from_shared(s: &hook::Shared) -> Cfg {
        Cfg { autoswitch: s.layout.load(Relaxed), autocorrect: s.autocorrect.load(Relaxed), yofikator: s.yofikator.load(Relaxed),
            double_caps: s.double_caps.load(Relaxed), ex_words: s.ex_words.lock().unwrap().clone(), rules: s.rules.lock().unwrap().clone(), ru_ctx: false }
    }
}

pub fn has_ru(s: &str) -> bool { s.chars().any(is_ru) }

/// Is the word, with or without the signs around it, among the exceptions?
fn word_listed(list: &[String], w: &str) -> bool { list.iter().any(|e| [w, bare(w)].iter().any(|x| e.to_lowercase() == x.to_lowercase())) }

/// One token (word with its punctuation) through the whole pipeline; used by the test field and the live hook.
pub fn fix_word(w: &str, cfg: &Cfg, st: &mut Stats) -> String {
    if w.is_empty() { return String::new(); }
    if word_listed(&cfg.ex_words, w) { return w.to_string(); }
    if let Some(r) = by_rule(w, &cfg.rules) {
        if has_ru(&r) != has_ru(w) { st.words += 1; st.chars += r.chars().count() as u32; } else if r != w { st.typos += 1; }
        return r;
    }
    // 1) wrong layout
    let switched = if cfg.autoswitch { detect(w, cfg.ru_ctx) } else { None };
    let whole = switched.as_deref().unwrap_or(w);
    if switched.is_some() { st.words += 1; st.chars += whole.chars().count() as u32; }
    // 2) the word itself, without the signs around it
    let start = whole.len() - whole.trim_start_matches(|c: char| !c.is_alphabetic()).len();
    let (head, rest) = whole.split_at(start);
    let (core, tail) = rest.split_at(rest.trim_end_matches(|c: char| !c.is_alphabetic()).len());
    let mut core = core.to_string();
    if cfg.double_caps { let f = fix_double_caps(&core); if f != core { st.caps += 1; core = f; } }
    let low = core.to_lowercase();
    if cfg.yofikator {
        if let Some((_, y)) = YO.iter().find(|(a, _)| *a == low) { core = map_case(&core, y); st.yo += 1; }
    }
    if cfg.autocorrect {
        let low = core.to_lowercase();
        if let Some((_, r)) = TYPOS.iter().find(|(a, b)| *a == low && a != b) { core = map_case(&core, r); st.typos += 1; }
    }
    format!("{head}{core}{tail}")
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned());
    let shot = value("--screenshot");
    let view = value("--view").unwrap_or_default(); // with --screenshot only: now, rules, exceptions, keys, settings, access + dark, pause, empty, small
    if let Some(p) = &shot { if let Some(d) = std::path::Path::new(p).parent() { let _ = std::fs::create_dir_all(d); } }
    let size = if view.contains("small") { [690.0, 480.0] } else { [700.0, 720.0] };
    let mut vb = egui::ViewportBuilder::default().with_inner_size(size).with_min_inner_size([690.0, 480.0]).with_title("Layout Flip")
        .with_fullsize_content_view(true).with_title_shown(false).with_titlebar_shown(false);
    let hide = args.iter().any(|a| a == "--hidden"); // started at login
    if shot.is_some() || hide { vb = vb.with_active(false); }
    let mut opts = eframe::NativeOptions { viewport: vb, ..Default::default() };
    #[cfg(target_os = "macos")]
    if shot.is_some() || hide {
        opts.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    #[cfg(target_os = "windows")]
    if shot.is_some() {
        opts.viewport = opts.viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
    }
    let sh = Arc::new(hook::Shared::default());
    if shot.is_none() { settings::load(&sh); hook::start(sh.clone()); }
    if args.iter().any(|a| a == "--ask-access") { hook::open_access_settings(); } // install.sh starts the app this way
    eframe::run_native("Layout Flip", opts, Box::new(move |cc| {
        kit::setup(&cc.egui_ctx);
        if shot.is_some() { cc.egui_ctx.set_theme(if view.contains("dark") { egui::Theme::Dark } else { egui::Theme::Light }); }
        #[cfg(target_os = "macos")]
        if shot.is_none() { tray::show(&sh); }
        Ok(Box::new(ui::App::new(shot, &view, hide, sh)))
    }))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    fn fix(w: &str) -> String {
        fix_word(w, &Cfg { autoswitch: true, ex_words: vec!["git".into()], ..Default::default() }, &mut Stats::default())
    }
    #[test]
    fn sample_sentence() {
        let (mut out, mut cfg) = (vec![], Cfg { autoswitch: true, autocorrect: true, yofikator: true, double_caps: true, ..Default::default() });
        for w in "ghbdtn! 'nj ckjdj yf,hfyj d ye;yjq hfcrkflrt? ASdf typed rjvgbkznjh teh tot".split(' ') {
            let f = fix_word(w, &cfg, &mut Stats::default());
            cfg.ru_ctx = has_ru(&f);
            out.push(f);
        }
        assert_eq!(out.join(" "), "привет! это слово набрано в нужной раскладке? Asdf typed компилятор the ещё");
    }
    #[test]
    fn right_words_stay() {
        for w in "not just next type right html photo project don't it's hello, \"hello\" CTA, STL: CTR csv PCs IDs grish.me main.rs index.html e.g. @grish \
            std::fs foo;bar user_id abc123 https://ya.ru vs git, еще, ключ: трафик (сайт) какой-то щас SEO-аудит".split_whitespace() {
            assert_eq!(fix(w), w);
        }
    }
    #[test]
    fn wrong_words_switch() {
        for (w, want) in [("yt", "не"), ("yf", "на"), ("relf", "куда"), (",tp", "без"), ("nj;t", "тоже"), ("vj;yj", "можно"), ("rk.x", "ключ"), ("ltkf.", "делаю"),
            ("ghbdtn,", "привет,"), ("ghbdtn^", "привет,"), ("(ghbdtn)", "(привет)"), ("\"nj", "Это"), ("GHBDTN", "ПРИВЕТ"), ("Vjcrdf", "Москва"),
            ("rfrjq-nj", "какой-то"), ("руддщ", "hello"), ("руддщб", "hello,"), ("еру", "the"), ("шы", "is"), ("гч", "ux"), ("гш", "ui"), ("цщквзкуыы", "wordpress")] {
            assert_eq!(fix(w), want, "{w}");
        }
    }
    #[test]
    fn a_letter_inside_a_word_takes_its_layout() {
        for (head, c, tail, ru_layout, want) in [("При", 'd', "ет", false, Some('в')), ("При", 'D', "ЕТ", false, Some('В')), ("he", 'д', "lo", true, Some('l')),
            ("лю", ',', "лю", false, Some('б')), ("привет", ',', "как", false, None), ("лю", ',', "лю", true, None), // a comma from the Russian layout
            ("При", 'в', "ет", true, None), ("При", 'd', "", false, None), ("", 'd', "ет", false, None), ("При", 'd', "et", false, None), ("При", '1', "ет", false, None)] {
            assert_eq!(inside(head, c, tail, ru_layout), want, "{head}{c}{tail}");
        }
        for (w, want) in [("Приdет", "Привет"), ("heдlo!", "hello!"), ("(Приdет)", "(Привет)"), ("пhиdет", "привет"), ("USBшный", "USBшный"), ("SMMщик", "SMMщик"), ("iPhoneом", "iPhoneом")] {
            assert_eq!(fix(w), want);
        }
    }
    #[test]
    fn own_rules_always_win() {
        let rule = |a: &str, b: &str| Rule { from: a.into(), to: b.into() };
        let mut cfg = Cfg { autoswitch: true, autocorrect: true, ex_words: vec!["стоп".into()],
            rules: vec![rule("РТЛ", "РЛТ"), rule("SEO", "SEO"), rule("люблю", "люблю"), rule("спс", "спасибо"), rule("стоп", "старт"), rule("tot", "tot")], ..Default::default() };
        for (w, want) in [("РТЛ", "РЛТ"), ("HNK", "РЛТ"), ("HKN", "РЛТ"), ("РЛТ", "РЛТ"), ("рлт", "РЛТ"), ("hkn", "РЛТ"), ("HKN,", "РЛТ,"), ("HKN^", "РЛТ,"), ("(РТЛ).", "(РЛТ)."),
            ("ЫУЩ", "SEO"), ("ЫУЩб", "SEO,"), ("ЫУЩ.", "SEO."), ("seo", "SEO"), ("k.,k.", "люблю"), ("K.,k.", "Люблю"), ("k.,k.!", "люблю!"), ("cgc", "спасибо"), ("Спс", "Спасибо"), ("СПС", "СПАСИБО"),
            ("tot", "tot"), ("еще", "еще"), ("РЛТБ", "РЛТБ"), ("стоп", "стоп"), ("ghbdtn", "привет")] {
            assert_eq!(fix_word(w, &cfg, &mut Stats::default()), want, "{w}");
        }
        cfg.autoswitch = false; // the rules do not depend on the layout switch
        assert_eq!(fix_word("HKN", &cfg, &mut Stats::default()), "РЛТ");
    }
    #[test]
    fn flipping_twice_changes_nothing() {
        for s in ["Привет, мир: ёж; «тест» №1 100%.", "Hello, world! [a] {b} it's \\ | ~`"] { assert_eq!(flip(&flip(s)), s); }
    }
}
