//! Toggles, exceptions and statistics between launches: a plain "key=value" file.
use crate::hook::Shared;
use crate::Rule;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;

static SAVED: Mutex<String> = Mutex::new(String::new());

fn path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support/Layout Flip/settings.txt"))
}
fn bools(s: &Shared) -> [(&'static str, &AtomicBool); 10] {
    [("autoswitch", &s.autoswitch), ("layout", &s.layout), ("autocorrect", &s.autocorrect), ("yofikator", &s.yofikator), ("double_caps", &s.double_caps),
     ("single_shift", &s.single_shift), ("double_shift", &s.double_shift), ("selection", &s.selection),
     ("paste_plain", &s.paste_plain), ("sound", &s.sound)]
}
fn counters(s: &Shared) -> [(&'static str, &AtomicU32); 5] {
    [("words", &s.words), ("chars", &s.chars), ("caps", &s.caps), ("yo", &s.yo), ("typos", &s.typos)]
}

fn to_text(s: &Shared) -> String {
    let mut o = String::new();
    for (k, v) in bools(s) { o += &format!("{k}={}\n", v.load(Relaxed)); }
    for (k, v) in counters(s) { o += &format!("{k}={}\n", v.load(Relaxed)); }
    for (k, list) in [("ex_word", &s.ex_words), ("ex_app", &s.ex_apps)] {
        for w in list.lock().unwrap().iter() { o += &format!("{k}={w}\n"); }
    }
    for r in s.rules.lock().unwrap().iter() { o += &format!("rule={}\t{}\n", r.from, r.to); }
    o
}
/// Unknown keys and broken values are skipped, so the defaults stay.
fn apply(s: &Shared, text: &str) {
    let (mut words, mut apps, mut rules) = (vec![], vec![], vec![]);
    for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
        if let Some((_, a)) = bools(s).iter().find(|x| x.0 == k) { if let Ok(b) = v.parse() { a.store(b, Relaxed); } }
        if let Some((_, a)) = counters(s).iter().find(|x| x.0 == k) { if let Ok(n) = v.parse() { a.store(n, Relaxed); } }
        if k == "ex_word" { words.push(v.to_string()); }
        if k == "ex_app" { apps.push(v.to_string()); }
        if k == "rule" { if let Some((from, to)) = v.split_once('\t') { rules.push(Rule { from: from.into(), to: to.into() }); } }
    }
    *s.ex_words.lock().unwrap() = words;
    *s.ex_apps.lock().unwrap() = apps;
    *s.rules.lock().unwrap() = rules;
}

pub fn load(s: &Shared) {
    match path().map(std::fs::read_to_string) {
        Some(Ok(t)) => { apply(s, &t); *SAVED.lock().unwrap() = t; }
        Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => eprintln!("settings not read: {e}"),
        _ => {} // first launch
    }
}
/// Writes only when something changed; through a temporary file, so a crash cannot leave half a file.
pub fn save(s: &Shared) {
    let text = to_text(s);
    let mut saved = SAVED.lock().unwrap();
    let Some(p) = path().filter(|_| *saved != text) else { return };
    let tmp = p.with_extension("tmp");
    let done = std::fs::create_dir_all(p.parent().unwrap()).and_then(|_| std::fs::write(&tmp, &text)).and_then(|_| std::fs::rename(&tmp, &p));
    match done { Ok(()) => *saved = text, Err(e) => eprintln!("settings not saved: {e}") }
}

#[test]
fn settings_survive_a_restart() {
    let a = Shared::default();
    a.sound.store(true, Relaxed); a.autoswitch.store(false, Relaxed); a.chars.store(42, Relaxed);
    *a.ex_words.lock().unwrap() = vec!["a=b".into(), "ключ".into()];
    a.ex_apps.lock().unwrap().clear();
    a.set_rule("РТЛ", "РЛТ"); a.set_rule("a=b", "a = b");
    let b = Shared::default();
    apply(&b, &(to_text(&a) + "junk\nsound=maybe\nrule=half\n"));
    assert_eq!(to_text(&a), to_text(&b));
}
