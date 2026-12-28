//! Global keyboard hook (macOS): watches typing in every app and fixes the word before its space / Enter / Tab gets through.
//! A letter put inside a word takes the layout of its neighbours at once.
//! A Shift tap changes the layout, double Shift / Option flips the selection or the word before the caret,
//! Left+Right Shift toggles autoswitching, Cmd+Shift+V pastes plain text.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use crate::{flip, Rule};

/// A fix the hook has made: what was typed, what it became, where.
#[derive(Clone)]
pub struct Fix { pub number: u32, pub from: String, pub to: String, pub app: String }

/// Settings and counters: the window, the hook and the settings file all use this one copy.
pub struct Shared {
    pub autoswitch: AtomicBool, // the main switch: off = pause, nothing is fixed by itself
    pub layout: AtomicBool, pub autocorrect: AtomicBool, pub yofikator: AtomicBool,
    pub double_caps: AtomicBool, pub single_shift: AtomicBool, pub double_shift: AtomicBool,
    pub selection: AtomicBool, pub paste_plain: AtomicBool, pub sound: AtomicBool,
    pub trusted: AtomicBool, pub running: AtomicBool,
    pub words: AtomicU32, pub chars: AtomicU32, pub caps: AtomicU32, pub yo: AtomicU32, pub typos: AtomicU32,
    pub ex_words: Mutex<Vec<String>>, pub ex_apps: Mutex<Vec<String>>,
    pub rules: Mutex<Vec<Rule>>,
    pub recent: Mutex<VecDeque<Fix>>, // newest first; what the user types stays in memory and is never written down
}
impl Shared {
    pub fn record(&self, from: &str, to: &str, app: &str) {
        let mut r = self.recent.lock().unwrap();
        let number = r.front().map_or(1, |f| f.number + 1);
        r.retain(|f| f.from != from); // the same word again moves up instead of repeating
        r.push_front(Fix { number, from: from.into(), to: to.into(), app: app.into() });
        r.truncate(8);
    }
    pub fn set_word_exception(&self, word: &str, on: bool) {
        let mut list = self.ex_words.lock().unwrap();
        list.retain(|w| w.to_lowercase() != word.to_lowercase());
        if on && !word.is_empty() { list.push(word.into()); }
    }
    /// "Always write `from` as `to`". The newest wish wins: the same words leave the exceptions.
    pub fn set_rule(&self, from: &str, to: &str) {
        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
        self.ex_words.lock().unwrap().retain(|w| ![from, to, &flip(from), &flip(to)].iter().any(|x| same(w, x)));
        let mut list = self.rules.lock().unwrap();
        list.retain(|r| !same(&r.from, from));
        list.push(Rule { from: from.into(), to: to.into() });
    }
    pub fn set_app_exception(&self, names: &[String], on: bool) {
        let mut list = self.ex_apps.lock().unwrap();
        list.retain(|e| !is_excluded(names, std::slice::from_ref(e)));
        if on && !names.is_empty() { list.push(names[0].clone()); }
    }
}
impl Default for Shared {
    fn default() -> Self {
        let on = || AtomicBool::new(true);
        Shared { autoswitch: on(), layout: on(), autocorrect: on(), yofikator: on(), double_caps: on(), single_shift: on(), double_shift: on(),
            selection: on(), paste_plain: on(), sound: AtomicBool::new(false),
            trusted: AtomicBool::new(false), running: AtomicBool::new(false),
            words: 0.into(), chars: 0.into(), caps: 0.into(), yo: 0.into(), typos: 0.into(),
            ex_words: Mutex::new(vec!["iPhone".into(), "git".into()]), ex_apps: Mutex::new(vec!["Terminal".into(), "iTerm".into()]),
            rules: Mutex::default(), recent: Mutex::default() }
    }
}

/// Call on the main thread before the window opens: the hook lives in the main run loop,
/// because the layout, dictionary and front-app calls belong there.
pub fn start(sh: Arc<Shared>) {
    #[cfg(target_os = "macos")]
    mac::start(sh);
    #[cfg(not(target_os = "macos"))]
    let _ = sh;
}

/// Shows the system request, which also puts the app into the Accessibility list, and opens that list.
/// Only the user can turn the switch on: macOS has no command for it.
pub fn open_access_settings() {
    #[cfg(target_os = "macos")]
    mac::ask_permission();
    let _ = std::process::Command::new("open").arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility").spawn();
}

#[derive(Debug, PartialEq)]
enum Tap { Shift, DoubleShift, Option, BothShifts }

const L_SHIFT: u64 = 0x2;
const R_SHIFT: u64 = 0x4;
const CAPS: u64 = 0x10000;
const SHIFT: u64 = 0x20000;
const CTRL: u64 = 0x40000;
const ALT: u64 = 0x80000;
const CMD: u64 = 0x100000;
const TAP: Duration = Duration::from_millis(500); // held longer = not a tap (Shift+scroll, second thoughts)
const DOUBLE: Duration = Duration::from_millis(400);

/// Tells taps on Shift and Option from their use as modifiers.
#[derive(Default)]
struct Taps { shift: u64, opt: bool, dirty: bool, since: Option<Instant>, last: Option<Instant> }

impl Taps {
    /// A key or a click came: whatever is held now is a modifier, not a tap.
    fn used(&mut self) { self.dirty = true; self.last = None; }

    fn change(&mut self, flags: u64, now: Instant) -> Option<Tap> {
        let shift = match flags & (L_SHIFT | R_SHIFT) {
            _ if flags & SHIFT == 0 => 0,
            0 => L_SHIFT, // keyboards that do not tell the sides apart
            s => s,
        };
        let opt = flags & ALT != 0;
        let (was_shift, was_opt) = (self.shift, self.opt);
        self.shift = shift; self.opt = opt;
        if was_shift == 0 && !was_opt && (shift != 0 || opt) { self.dirty = false; self.since = Some(now); }
        if flags & (CTRL | CMD) != 0 || (shift != 0 && opt) { self.used(); }
        if self.dirty { return None; }
        if shift == L_SHIFT | R_SHIFT { self.used(); return Some(Tap::BothShifts); }
        let released = (was_shift != 0 || was_opt) && shift == 0 && !opt;
        if !released || self.since.map_or(true, |t| now - t > TAP) { return None; }
        if was_opt { self.last = None; return Some(Tap::Option); }
        if self.last.take().is_some_and(|t| now - t < DOUBLE) { return Some(Tap::DoubleShift); }
        self.last = Some(now);
        Some(Tap::Shift)
    }
}

/// The nearest word on the line before the caret, and what stands between them. None: there is no word on this line.
/// A line break or a tab is never crossed: typing it again could send a message or leave the field.
fn word_before(text: &str) -> Option<(&str, &str)> {
    let line = text.rsplit(['\n', '\r', '\t', '\u{2028}', '\u{2029}', '\u{fffc}']).next()?; // fffc: a picture inside the text
    let letter = line.rfind(char::is_alphabetic)?;
    let start = line[..letter].char_indices().rev().find(|(_, c)| c.is_whitespace()).map_or(0, |(i, c)| i + c.len_utf8());
    let end = line[letter..].find(char::is_whitespace).map_or(line.len(), |i| letter + i);
    Some((&line[start..end], &line[end..]))
}
/// The part of a word that touches the caret from the left / from the right.
fn head(text: &str) -> &str { text.rsplit(char::is_whitespace).next().unwrap_or("") }
fn tail(text: &str) -> &str { text.split(char::is_whitespace).next().unwrap_or("") }

/// An exception matches the visible name, the .app file name or the bundle id.
pub fn is_excluded(app: &[String], list: &[String]) -> bool {
    app.iter().any(|a| list.iter().any(|e| a.to_lowercase() == e.trim().to_lowercase()))
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use crate::{fix_word, flip, has_ru, inside, settings, sys, tray, word_listed, Cfg, Stats};
    use std::ffi::c_void;
    use std::sync::atomic::Ordering::Relaxed;

    type Ref = *mut c_void;
    const NULL: Ref = std::ptr::null_mut();
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        static kAXTrustedCheckOptionPrompt: Ref;
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: Ref) -> bool;
        fn AXUIElementCreateSystemWide() -> Ref;
        fn AXUIElementSetMessagingTimeout(e: Ref, seconds: f32) -> i32;
        fn AXUIElementCopyAttributeValue(e: Ref, name: Ref, out: *mut Ref) -> i32;
        fn AXUIElementCopyParameterizedAttributeValue(e: Ref, name: Ref, param: Ref, out: *mut Ref) -> i32;
        fn AXValueCreate(ty: u32, value: *const c_void) -> Ref;
        fn AXValueGetValue(v: Ref, ty: u32, out: *mut c_void) -> bool;
        fn AXValueGetTypeID() -> usize;
        fn CGEventTapCreate(tap: u32, place: u32, opts: u32, mask: u64,
            cb: extern "C" fn(Ref, u32, Ref, Ref) -> Ref, user: Ref) -> Ref;
        fn CGEventTapEnable(tap: Ref, on: bool);
        fn CGEventTapPostEvent(proxy: Ref, e: Ref);
        fn CGEventGetIntegerValueField(e: Ref, f: u32) -> i64;
        fn CGEventSetIntegerValueField(e: Ref, f: u32, v: i64);
        fn CGEventGetFlags(e: Ref) -> u64;
        fn CGEventSetFlags(e: Ref, flags: u64);
        fn CGEventKeyboardSetUnicodeString(e: Ref, len: usize, buf: *const u16);
        fn CGEventCreateKeyboardEvent(src: Ref, key: u16, down: bool) -> Ref;
        fn CGEventPost(tap: u32, e: Ref);
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopCommonModes: Ref;
        static kCFBooleanTrue: Ref;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFDictionaryCreate(a: Ref, keys: *const Ref, values: *const Ref, n: i64, kc: *const c_void, vc: *const c_void) -> Ref;
        fn CFMachPortCreateRunLoopSource(a: Ref, port: Ref, order: i64) -> Ref;
        fn CFMachPortInvalidate(port: Ref);
        fn CFRunLoopGetMain() -> Ref;
        fn CFRunLoopAddSource(rl: Ref, src: Ref, mode: Ref);
        fn CFRunLoopAddTimer(rl: Ref, timer: Ref, mode: Ref);
        fn CFRunLoopTimerCreate(a: Ref, first: f64, every: f64, flags: u64, order: i64, cb: extern "C" fn(Ref, Ref), ctx: Ref) -> Ref;
        fn CFRelease(r: Ref);
        fn CFDataGetBytePtr(d: Ref) -> *const u8;
        fn CFGetTypeID(r: Ref) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFNumberGetTypeID() -> usize;
        fn CFNumberGetValue(n: Ref, ty: i64, out: *mut c_void) -> bool;
        fn CFStringCreateWithCString(a: Ref, s: *const u8, enc: u32) -> Ref;
        fn CFStringGetCString(s: Ref, buf: *mut u8, size: i64, enc: u32) -> bool;
        fn CFStringGetLength(s: Ref) -> i64;
        fn CFStringGetMaximumSizeForEncoding(len: i64, enc: u32) -> i64;
    }
    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        static kTISPropertyInputSourceID: Ref;
        static kTISPropertyUnicodeKeyLayoutData: Ref;
        fn TISCopyCurrentKeyboardLayoutInputSource() -> Ref;
        fn UCKeyTranslate(layout: *const u8, key: u16, action: u16, mods: u32, kbd: u32, opts: u32, dead: *mut u32, max: usize, n: *mut usize, out: *mut u16) -> i32;
        fn TISCopyCurrentKeyboardInputSource() -> Ref;
        fn TISGetInputSourceProperty(s: Ref, key: Ref) -> Ref;
        fn TISCopyInputSourceForLanguage(lang: Ref) -> Ref;
        fn TISSelectInputSource(s: Ref) -> i32;
    }
    extern "C" {
        static _dispatch_main_q: c_void;
        fn dispatch_async_f(q: *const c_void, ctx: Ref, f: extern "C" fn(Ref));
    }

    const UTF8: u32 = 0x0800_0100;
    const MARK: i64 = 0x5157; // our own synthetic events carry this value in user-data
    const BACKSPACE: u16 = 51;
    const KEY_C: u16 = 8;
    const KEY_V: u16 = 9;
    const LEFT: u16 = 123;
    const RIGHT: u16 = 124;
    const ARROW: u64 = 0xA0_0000; // the flags a real arrow key carries
    const NEAR: i64 = 200; // how much text around the caret is read

    struct State {
        sh: Arc<Shared>, port: Ref, taps: Taps,
        buf: String,                  // the word being typed
        last: Option<(String, char)>, // the finished word and what ended it, while the caret is still right after them
        inside: bool,                 // there were letters right before the caret when `buf` began: it is only a part of the word
        by_hand: bool,                // the user flipped or came back to this word: do not autoswitch it
        ru_ctx: bool,
    }
    unsafe impl Send for State {} // only the main thread touches it
    static ST: Mutex<Option<State>> = Mutex::new(None);
    static CLIP: Mutex<()> = Mutex::new(()); // one clipboard job at a time

    impl State {
        fn forget(&mut self) { self.buf.clear(); self.last = None; self.by_hand = false; self.inside = false; }
        fn off_here(&self) -> bool { is_excluded(&sys::front_app_names(), &self.sh.ex_apps.lock().unwrap()) }
    }

    pub fn start(sh: Arc<Shared>) {
        *ST.lock().unwrap() = Some(State { sh, port: NULL, taps: Taps::default(), buf: String::new(), last: None, inside: false, by_hand: false, ru_ctx: false });
        sys::known("слово", true); sys::known("word", false); // the first lookup is slow, do it before typing starts
        unsafe {
            let timer = CFRunLoopTimerCreate(NULL, 0.0, 2.0, 0, 0, tick, NULL);
            CFRunLoopAddTimer(CFRunLoopGetMain(), timer, kCFRunLoopCommonModes);
        }
    }

    pub fn ask_permission() {
        unsafe {
            let o = CFDictionaryCreate(NULL, &kAXTrustedCheckOptionPrompt, &kCFBooleanTrue, 1, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
            AXIsProcessTrustedWithOptions(o);
            CFRelease(o);
        }
    }

    /// Every 2 s: hook on once access is granted, let go when it is taken away
    /// (an active tap without access would block the keyboard), save what changed.
    extern "C" fn tick(_t: Ref, _u: Ref) {
        // try_lock: a system call made below may spin the run loop and come back here
        let Ok(mut g) = ST.try_lock() else { return };
        let Some(st) = g.as_mut() else { return };
        let trusted = unsafe { AXIsProcessTrusted() };
        unsafe {
            if trusted && st.port.is_null() {
                let mask: u64 = 1 << 1 | 1 << 3 | 1 << 10 | 1 << 12; // left and right mouse down, key down, modifiers
                st.port = CGEventTapCreate(1, 0, 0, mask, callback, NULL);
                if !st.port.is_null() {
                    let src = CFMachPortCreateRunLoopSource(NULL, st.port, 0);
                    CFRunLoopAddSource(CFRunLoopGetMain(), src, kCFRunLoopCommonModes);
                    CFRelease(src);
                }
            } else if !trusted && !st.port.is_null() {
                CFMachPortInvalidate(st.port); CFRelease(st.port);
                st.port = NULL;
            }
        }
        st.sh.trusted.store(trusted, Relaxed);
        st.sh.running.store(!st.port.is_null(), Relaxed);
        tray::refresh(&st.sh);
        settings::save(&st.sh);
    }

    extern "C" fn callback(proxy: Ref, ty: u32, ev: Ref, _u: Ref) -> Ref {
        let Ok(mut g) = ST.try_lock() else { return ev };
        let Some(st) = g.as_mut() else { return ev };
        unsafe {
            if ty >= 0xFFFF_FFFE { // macOS switched the tap off (timeout)
                if AXIsProcessTrusted() && !st.port.is_null() { CGEventTapEnable(st.port, true); }
                st.forget();
                return ev;
            }
            if CGEventGetIntegerValueField(ev, 42) == MARK { return ev; }
            if handle(st, proxy, ty, ev) { ev } else { NULL }
        }
    }

    /// Returns false when the event must not reach the app.
    unsafe fn handle(st: &mut State, proxy: Ref, ty: u32, ev: Ref) -> bool {
        let flags = CGEventGetFlags(ev);
        if ty == 12 {
            if let Some(t) = st.taps.change(flags, Instant::now()) { if !st.off_here() { on_tap(st, proxy, t); } }
            return true;
        }
        st.taps.used();
        if ty != 10 { st.forget(); return true; } // a click moves the caret
        let key = CGEventGetIntegerValueField(ev, 9) as u16;
        if flags & (CMD | CTRL) != 0 {
            st.forget();
            let plain = key == KEY_V && flags & (CMD | CTRL | ALT | SHIFT) == CMD | SHIFT;
            if !plain || !st.sh.paste_plain.load(Relaxed) || st.off_here() || !sys::clip_has_text() { return true; }
            std::thread::spawn(|| {
                let _one = CLIP.lock();
                match (sys::Clip::save(), sys::clip_text()) {
                    (Some(saved), Some(t)) => paste(&t, saved),
                    _ => unsafe { shortcut(KEY_V, CMD | SHIFT) }, // no access to the clipboard: let the app handle the key itself
                }
            });
            return false;
        }
        if key == BACKSPACE {
            if flags & ALT != 0 { st.forget(); }
            else if st.buf.pop().is_none() {
                // the space is gone, the caret is back at the previous word
                if let Some((w, ' ')) = st.last.take() { st.buf = w; st.by_hand = true; }
            } else if st.buf.is_empty() { st.by_hand = false; }
            return true;
        }
        match typed_char(key, flags, CGEventGetIntegerValueField(ev, 10) as u32) {
            Some(c @ (' ' | '\r' | '\n' | '\t')) => finish_word(st, proxy, c),
            Some(c) if !c.is_control() => {
                let first = st.buf.is_empty() && st.last.is_none(); // the caret came here by a click or an arrow
                let moved = if first { first_key(st, c) } else { None };
                st.buf.push(moved.unwrap_or(c)); st.last = None;
                if let Some(n) = moved { replace(proxy, 0, &n.to_string()); return false; }
            }
            _ => st.forget(), // arrows, F-keys, Esc
        }
        true
    }

    /// Looks at the text around the caret; returns the letter to type instead when the key is in the wrong layout for this word.
    unsafe fn first_key(st: &mut State, c: char) -> Option<char> {
        st.inside = false;
        if st.off_here() { return None; }
        let (before, _, after) = ax_text(0.1)?; // the key waits for the answer, so not for long
        let (head, tail) = (head(&before), tail(&after));
        st.inside = head.ends_with(char::is_alphabetic);
        let sh = st.sh.clone();
        if !sh.autoswitch.load(Relaxed) || !sh.layout.load(Relaxed) { return None; }
        let n = inside(head, c, tail, current_is_ru())?;
        let (from, to) = (format!("{head}{c}{tail}"), format!("{head}{n}{tail}"));
        if word_listed(&sh.ex_words.lock().unwrap(), &from) { return None; }
        select_layout(has_ru(&to)); switched(&sh);
        Stats { words: 1, chars: 1, ..Default::default() }.add_to(&sh);
        sh.record(&from, &to, sys::front_app_names().first().map_or("", |s| s));
        Some(n)
    }

    unsafe fn on_tap(st: &mut State, proxy: Ref, tap: Tap) {
        let sh = st.sh.clone();
        let single = sh.single_shift.load(Relaxed);
        match tap {
            Tap::BothShifts => { sh.autoswitch.fetch_xor(true, Relaxed); tray::refresh(&sh); }
            Tap::Shift if single => { select_layout(!current_is_ru()); switched(&sh); }
            Tap::DoubleShift if sh.double_shift.load(Relaxed) => {
                if single { select_layout(!current_is_ru()); } // undo the first tap
                flip_last(st, proxy);
            }
            Tap::DoubleShift if single => { select_layout(!current_is_ru()); switched(&sh); }
            Tap::Option if sh.double_shift.load(Relaxed) => flip_last(st, proxy),
            _ => {}
        }
    }

    fn switched(sh: &Shared) { if sh.sound.load(Relaxed) { sys::play_switch_sound(); } }

    /// Runs before the space / Enter / Tab reaches the app, so Enter never sends the unfixed word.
    unsafe fn finish_word(st: &mut State, proxy: Ref, delim: char) {
        let raw = std::mem::take(&mut st.buf);
        let (by_hand, part) = (std::mem::take(&mut st.by_hand), std::mem::take(&mut st.inside));
        st.last = None;
        if raw.is_empty() { return; }
        if raw.chars().count() > 40 || !st.sh.autoswitch.load(Relaxed) { return; } // a link or a key, not a word; or a pause
        let app = sys::front_app_names();
        if is_excluded(&app, &st.sh.ex_apps.lock().unwrap()) { return; }
        let mut stats = Stats::default();
        let mut cfg = Cfg::from_shared(&st.sh);
        cfg.autoswitch &= !by_hand; cfg.ru_ctx = st.ru_ctx && !part; // the end of a word is not a word of one letter
        if by_hand || part { cfg.rules.clear(); }
        let fixed = fix_word(&raw, &cfg, &mut stats);
        st.ru_ctx = has_ru(&fixed);
        if fixed != raw {
            replace(proxy, raw.chars().count(), &fixed);
            if stats.words > 0 { select_layout(st.ru_ctx); switched(&st.sh); }
            stats.add_to(&st.sh);
            st.sh.record(&raw, &fixed, app.first().map_or("", |s| s));
        }
        if !part { st.last = Some((fixed, delim)); }
    }

    /// The selection or the nearest word before the caret. A word that has just been typed is known without asking the app.
    unsafe fn flip_last(st: &mut State, proxy: Ref) {
        let typed = if st.inside { None } else if !st.buf.is_empty() { Some((st.buf.clone(), None)) }
            else { st.last.clone().filter(|(_, d)| *d == ' ').map(|(w, d)| (w, Some(d))) };
        let Some((word, delim)) = typed.filter(|(w, _)| flip(w) != *w) else {
            st.forget();
            let sh = st.sh.clone();
            std::thread::spawn(move || flip_at_caret(sh));
            return;
        };
        let f = flip(&word);
        let tail: String = delim.iter().collect();
        replace(proxy, word.chars().count() + tail.len(), &format!("{f}{tail}"));
        select_layout(has_ru(&f));
        switched(&st.sh);
        Stats { words: 1, chars: f.chars().count() as u32, ..Default::default() }.add_to(&st.sh);
        st.ru_ctx = has_ru(&f);
        match delim { None => { st.buf = f; st.by_hand = true; } Some(d) => st.last = Some((f, d)) }
    }

    /// Off the main thread: waits for the other app.
    fn flip_at_caret(sh: Arc<Shared>) {
        let _one = CLIP.lock();
        let Some(f) = (match unsafe { ax_text(0.5) } {
            Some((_, Some(text), _)) if !text.is_empty() => flip_selection(&sh, &text, None),
            Some((before, None, after)) if !before.is_empty() || !after.is_empty() => word_before(&before).and_then(|(w, gap)| retype(w, gap)),
            _ => flip_by_keys(&sh), // no answer, or an empty helper field, as in Google Docs
        }) else { return };
        Stats { words: f.split_whitespace().count() as u32, chars: f.chars().count() as u32, ..Default::default() }.add_to(&sh);
        let ctx = Box::into_raw(Box::new((has_ru(&f), sh)));
        unsafe { dispatch_async_f(&_dispatch_main_q, ctx as Ref, after_selection); }
    }
    fn flip_selection(sh: &Shared, text: &str, saved: Option<sys::Clip>) -> Option<String> {
        let f = flip(text);
        if f == text || !sh.selection.load(Relaxed) { if let Some(s) = saved { s.restore(); } return None; }
        paste(&f, saved.or_else(sys::Clip::save)?);
        Some(f)
    }
    /// Replaces the word before the caret; `gap` is what stands between them.
    fn retype(word: &str, gap: &str) -> Option<String> {
        let f = flip(word);
        if f == word { return None; }
        unsafe { type_over(word.chars().count() + gap.chars().count(), &format!("{f}{gap}"), |e| CGEventPost(1, e)); }
        Some(f)
    }
    /// The app does not tell its text: copy the selection, and when there is none, select backwards until the whole word is in.
    fn flip_by_keys(sh: &Shared) -> Option<String> {
        let saved = sys::Clip::save()?;
        let copy = || {
            let before = sys::clip_count();
            unsafe { shortcut(KEY_C, CMD); }
            (0..20).any(|_| { std::thread::sleep(Duration::from_millis(20)); sys::clip_count() != before }).then(sys::clip_text).flatten()
        };
        // shortcut: editors copy the whole line when nothing is selected, so text ending in a line break is
        // taken for no selection; revisit if flipping whole paragraphs is needed there
        let line = copy();
        if let Some(t) = line.as_ref().filter(|t| !t.is_empty() && !t.ends_with('\n')) { return flip_selection(sh, t, Some(saved)); }
        let mut seen = String::new();
        if !unsafe { ax_is_list() } { // there the arrows move the selection
            for _ in 0..8 {
                unsafe { shortcut(LEFT, ALT | SHIFT | ARROW); }
                let Some(t) = copy().filter(|t| Some(t) != line.as_ref() && t.len() > seen.len()) else { break };
                seen = t;
                if word_before(&seen).is_some_and(|(w, gap)| w.len() + gap.len() < seen.len()) { break; }
            }
        }
        if !seen.is_empty() { unsafe { shortcut(RIGHT, ARROW); } } // the caret is back in its place
        let f = word_before(&seen).and_then(|(w, gap)| retype(w, gap));
        saved.restore();
        f
    }
    extern "C" fn after_selection(ctx: Ref) {
        let (ru, sh) = *unsafe { Box::from_raw(ctx as *mut (bool, Arc<Shared>)) };
        unsafe { select_layout(ru); }
        switched(&sh);
    }

    /// Pastes `text`, then puts the user's clipboard back unless something new was copied meanwhile.
    fn paste(text: &str, saved: sys::Clip) {
        let mine = sys::clip_set(text);
        unsafe { shortcut(KEY_V, CMD); }
        std::thread::sleep(Duration::from_millis(500)); // the app reads the clipboard some time after the key
        if sys::clip_count() == mine { saved.restore(); }
    }

    unsafe fn ax_attr(e: Ref, name: &[u8]) -> Option<Ref> {
        let (key, mut out) = (CFStringCreateWithCString(NULL, name.as_ptr(), UTF8), NULL);
        let err = AXUIElementCopyAttributeValue(e, key, &mut out);
        CFRelease(key);
        (err == 0 && !out.is_null()).then_some(out)
    }
    unsafe fn ax_string(v: Ref) -> Option<String> {
        let s = if CFGetTypeID(v) == CFStringGetTypeID() { cf_string(v) } else { None };
        CFRelease(v);
        s
    }
    unsafe fn ax_focused() -> Option<Ref> {
        let all = AXUIElementCreateSystemWide();
        let field = ax_attr(all, b"AXFocusedUIElement\0");
        CFRelease(all);
        field
    }
    unsafe fn ax_is_list() -> bool {
        let Some(field) = ax_focused() else { return false };
        let role = ax_attr(field, b"AXRole\0").and_then(|r| ax_string(r)).unwrap_or_default();
        CFRelease(field);
        ["AXList", "AXOutline", "AXTable", "AXBrowser", "AXGrid"].contains(&role.as_str())
    }
    /// Text of the focused field: up to NEAR characters before the caret, the selection (if any), as much after. None when the app does not say.
    unsafe fn ax_text(timeout: f32) -> Option<(String, Option<String>, String)> {
        let all = AXUIElementCreateSystemWide();
        AXUIElementSetMessagingTimeout(all, timeout); // on this element it is set for the whole app
        CFRelease(all);
        let field = ax_focused()?;
        let text = ax_field_text(field);
        CFRelease(field);
        text
    }
    unsafe fn ax_field_text(field: Ref) -> Option<(String, Option<String>, String)> {
        let v = ax_attr(field, b"AXSelectedTextRange\0")?;
        let mut sel = [0i64; 2]; // CFRange: where, how long; counted in UTF-16
        let ok = CFGetTypeID(v) == AXValueGetTypeID() && AXValueGetValue(v, 4, sel.as_mut_ptr() as Ref);
        CFRelease(v);
        let [at, len] = sel;
        if !ok || at < 0 || len < 0 { return None; }
        let mut whole: Option<Vec<u16>> = None; // read only when the app cannot give a part
        let total = ax_attr(field, b"AXNumberOfCharacters\0").and_then(|n| {
            let mut t = 0i64;
            let ok = CFGetTypeID(n) == CFNumberGetTypeID() && CFNumberGetValue(n, 4, &mut t as *mut i64 as Ref);
            CFRelease(n);
            ok.then_some(t)
        });
        let mut part = |from: i64, to: i64| -> Option<String> {
            if let Some(to) = total.map(|t| to.min(t)) {
                if from >= to { return Some(String::new()); }
                let range = AXValueCreate(4, [from, to - from].as_ptr() as *const c_void);
                let (key, mut out) = (CFStringCreateWithCString(NULL, b"AXStringForRange\0".as_ptr(), UTF8), NULL);
                let err = AXUIElementCopyParameterizedAttributeValue(field, key, range, &mut out);
                CFRelease(key); CFRelease(range);
                if err == 0 && !out.is_null() { return ax_string(out); }
            }
            if whole.is_none() { whole = Some(ax_attr(field, b"AXValue\0").and_then(|v| ax_string(v))?.encode_utf16().collect()); }
            let w = whole.as_ref()?;
            let cut = |i: i64| (i.max(0) as usize).min(w.len());
            Some(String::from_utf16_lossy(&w[cut(from)..cut(to)]))
        };
        let (before, after) = (part((at - NEAR).max(0), at)?, part(at + len, at + len + NEAR)?);
        let selected = if len > 0 { Some(ax_attr(field, b"AXSelectedText\0").and_then(|v| ax_string(v)).unwrap_or_default()) } else { None };
        Some((before, selected, after))
    }
    unsafe fn cf_string(s: Ref) -> Option<String> {
        let mut buf = vec![0u8; CFStringGetMaximumSizeForEncoding(CFStringGetLength(s), UTF8) as usize + 1];
        if !CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as i64, UTF8) { return None; }
        buf.truncate(buf.iter().position(|b| *b == 0)?);
        String::from_utf8(buf).ok()
    }

    /// Backspace `del` times, then type `text`; all of it goes ahead of the event being handled.
    unsafe fn replace(proxy: Ref, del: usize, text: &str) {
        type_over(del, text, |e| CGEventTapPostEvent(proxy, e));
    }
    unsafe fn type_over(del: usize, text: &str, post: impl Fn(Ref)) {
        for _ in 0..del { key(BACKSPACE, None, 0, &post); }
        for ch in text.chars() { key(0, Some(ch), 0, &post); }
    }
    unsafe fn shortcut(code: u16, flags: u64) { key(code, None, flags, |e| CGEventPost(1, e)); }
    /// Flags are set explicitly: a held Shift must not leak into our keys.
    unsafe fn key(code: u16, ch: Option<char>, flags: u64, post: impl Fn(Ref)) {
        for down in [true, false] {
            let e = CGEventCreateKeyboardEvent(NULL, code, down);
            if e.is_null() { continue; }
            if let Some(ch) = ch { let mut b = [0u16; 2]; let u = ch.encode_utf16(&mut b); CGEventKeyboardSetUnicodeString(e, u.len(), u.as_ptr()); }
            CGEventSetFlags(e, flags);
            CGEventSetIntegerValueField(e, 42, MARK);
            post(e);
            CFRelease(e);
        }
    }

    /// The character this key gives in the current layout, the way apps read it. The string stored in the event
    /// is no good: when another program posts the key, it ignores both the layout and Shift.
    unsafe fn typed_char(code: u16, flags: u64, kbd: u32) -> Option<char> {
        let src = TISCopyCurrentKeyboardLayoutInputSource();
        if src.is_null() { return None; }
        let data = TISGetInputSourceProperty(src, kTISPropertyUnicodeKeyLayoutData);
        let (mut dead, mut n, mut out) = (0u32, 0usize, [0u16; 4]);
        if !data.is_null() {
            let mods = (flags & SHIFT != 0) as u32 * 2 + (flags & CAPS != 0) as u32 * 4 + (flags & ALT != 0) as u32 * 8;
            UCKeyTranslate(CFDataGetBytePtr(data), code, 0, mods, kbd, 1, &mut dead, 4, &mut n, out.as_mut_ptr());
        }
        CFRelease(src);
        char::decode_utf16(out[..n.min(4)].iter().copied()).next()?.ok()
    }
    unsafe fn current_is_ru() -> bool {
        let cur = TISCopyCurrentKeyboardInputSource();
        if cur.is_null() { return false; }
        let id = TISGetInputSourceProperty(cur, kTISPropertyInputSourceID);
        let ru = !id.is_null() && cf_string(id).is_some_and(|s| s.to_lowercase().contains("russian"));
        CFRelease(cur);
        ru
    }
    unsafe fn select_layout(ru: bool) {
        let lang = CFStringCreateWithCString(NULL, if ru { b"ru\0".as_ptr() } else { b"en\0".as_ptr() }, UTF8);
        let src = TISCopyInputSourceForLanguage(lang);
        if !src.is_null() { TISSelectInputSource(src); CFRelease(src); }
        CFRelease(lang);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const L: u64 = SHIFT | L_SHIFT;
    const R: u64 = SHIFT | R_SHIFT;

    /// Feeds (flags, milliseconds) steps and returns what they meant.
    fn play(steps: &[(u64, u64)]) -> Vec<Tap> {
        let (mut t, t0) = (Taps::default(), Instant::now());
        steps.iter().filter_map(|(f, ms)| t.change(*f, t0 + Duration::from_millis(*ms))).collect()
    }
    #[test]
    fn taps() {
        assert_eq!(play(&[(L, 0), (0, 80)]), [Tap::Shift]);
        assert_eq!(play(&[(L, 0), (0, 80), (L, 200), (0, 280)]), [Tap::Shift, Tap::DoubleShift]);
        assert_eq!(play(&[(L, 0), (0, 80), (L, 900), (0, 980)]), [Tap::Shift, Tap::Shift]);
        assert_eq!(play(&[(ALT, 0), (0, 80)]), [Tap::Option]);
        assert_eq!(play(&[(L, 0), (0, 900)]), []); // held, not tapped
        assert_eq!(play(&[(L, 0), (L | CMD, 50), (L, 90), (0, 120)]), []); // Cmd+Shift let go
        assert_eq!(play(&[(L, 0), (L | ALT, 50), (ALT, 90), (0, 120)]), []);
    }
    #[test]
    fn both_shifts_then_a_normal_tap() {
        // whichever Shift goes up first, nothing sticks and the next tap works
        for one in [L, R] {
            assert_eq!(play(&[(L, 0), (L | R, 50), (one, 100), (0, 150), (L, 1000), (0, 1080)]), [Tap::BothShifts, Tap::Shift]);
        }
    }
    #[test]
    fn typing_and_clicks_are_not_taps() {
        let (mut t, now) = (Taps::default(), Instant::now());
        t.change(L, now); t.used();
        assert_eq!(t.change(0, now), None);
        // a letter between two taps: not a double tap
        t.change(L, now); assert_eq!(t.change(0, now), Some(Tap::Shift));
        t.used();
        t.change(L, now); assert_eq!(t.change(0, now), Some(Tap::Shift));
    }
    #[test]
    fn recent_fixes_and_exceptions() {
        let s = Shared::default();
        for w in ["a", "b", "a"] { s.record(w, "x", "app"); }
        let seen: Vec<_> = s.recent.lock().unwrap().iter().map(|f| (f.from.clone(), f.number)).collect();
        assert_eq!(seen, [("a".to_string(), 3), ("b".to_string(), 2)]);
        s.set_word_exception("Git", true); // already there in another case: no twin
        assert_eq!(*s.ex_words.lock().unwrap(), ["iPhone", "Git"]);
        s.set_rule("git", "Git"); s.set_rule("GIT", "git"); // a rule takes the word out of the exceptions and replaces the older rule
        assert_eq!((s.ex_words.lock().unwrap().len(), s.rules.lock().unwrap().clone()), (1, vec![Rule { from: "GIT".into(), to: "git".into() }]));
        let app = ["Терминал", "Terminal", "com.apple.Terminal"].map(String::from);
        s.set_app_exception(&app, false); // listed under another of its names
        assert_eq!(*s.ex_apps.lock().unwrap(), ["iTerm"]);
    }
    #[test]
    fn words_around_the_caret() {
        for (text, want) in [("мир ghbdtn", Some(("ghbdtn", ""))), ("ye;yj  ", Some(("ye;yj", "  "))), ("a\nслово ", Some(("слово", " "))), ("слово – ", Some(("слово", " – "))), ("слово\n", None), ("слово\t", None), ("  ", None), ("", None)] {
            assert_eq!(word_before(text), want, "{text:?}");
        }
        assert_eq!((head("мой При"), tail("ет, да"), head("мой "), tail(" да")), ("При", "ет,", "", ""));
    }
    #[test]
    fn excluded_apps() {
        let app = ["Терминал", "Terminal", "com.apple.Terminal"].map(String::from);
        for name in ["terminal", "Терминал", " com.apple.terminal "] { assert!(is_excluded(&app, &[name.into()]), "{name}"); }
        assert!(!is_excluded(&app, &["Term".into()]) && !is_excluded(&app, &[]));
    }
}
