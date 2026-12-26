//! macOS services: dictionary, front app, sound, clipboard, login item.
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSApplicationActivationPolicy, NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting, NSRunningApplication, NSSound, NSSpellChecker, NSWorkspace};
use objc2_foundation::{ns_string, NSArray, NSNotFound, NSString};
use std::path::PathBuf;

/// Is this lowercase word in the system dictionary? Names count too ("москва"), so the capitalised form is tried as well.
pub fn known(word: &str, ru: bool) -> bool {
    let lang = if ru { ns_string!("ru") } else { ns_string!("en") };
    let mut cs = word.chars();
    let title: String = cs.next().map(|c| c.to_uppercase().collect::<String>() + cs.as_str()).unwrap_or_default();
    autoreleasepool(|_| unsafe {
        let sc = NSSpellChecker::sharedSpellChecker();
        [word, &title].iter().any(|w| sc.checkSpellingOfString_startingAt_language_wrap_inSpellDocumentWithTag_wordCount(
            &NSString::from_str(w), 0, Some(lang), false, 0, std::ptr::null_mut()).location == NSNotFound as usize)
    })
}

/// Every name an app may be listed under: "Терминал", "Terminal" (Terminal.app), "com.apple.Terminal".
fn app_names(app: &NSRunningApplication) -> Vec<String> {
    unsafe {
        let file = app.bundleURL().and_then(|u| u.lastPathComponent()).map(|s| s.to_string().trim_end_matches(".app").to_string());
        [app.localizedName().map(|s| s.to_string()), file, app.bundleIdentifier().map(|s| s.to_string())].into_iter().flatten().collect()
    }
}
pub fn front_app_names() -> Vec<String> {
    autoreleasepool(|_| unsafe { NSWorkspace::sharedWorkspace().frontmostApplication() }.map(|a| app_names(&a)).unwrap_or_default())
}
/// Apps with a window and a Dock icon, by name; this app has none.
pub fn running_apps() -> Vec<Vec<String>> {
    let mut apps: Vec<_> = autoreleasepool(|_| unsafe {
        NSWorkspace::sharedWorkspace().runningApplications().iter().filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular).map(app_names).filter(|n| !n.is_empty()).collect()
    });
    apps.sort_by_key(|n: &Vec<String>| n[0].to_lowercase());
    apps
}
pub fn reduce_motion() -> bool { unsafe { NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() } }

pub fn play_switch_sound() {
    unsafe { if let Some(s) = NSSound::soundNamed(ns_string!("Tink")) { s.stop(); s.play(); } }
}

/// What the clipboard held, with every type of every item, so that it can be put back untouched.
pub struct Clip(Vec<Retained<NSPasteboardItem>>);

impl Clip {
    /// None when there is something, but macOS does not let us read it: then the clipboard must not be touched.
    pub fn save() -> Option<Clip> {
        unsafe {
            let pb = NSPasteboard::generalPasteboard();
            let (mut copies, mut read) = (vec![], false);
            for old in pb.pasteboardItems().iter().flat_map(|a| a.iter()) {
                let new = NSPasteboardItem::new();
                for t in old.types().iter() { if let Some(d) = old.dataForType(t) { new.setData_forType(&d, t); read = true; } }
                copies.push(new);
            }
            (read || pb.types().map_or(true, |t| t.is_empty())).then_some(Clip(copies))
        }
    }
    pub fn restore(self) {
        unsafe {
            let pb = NSPasteboard::generalPasteboard();
            pb.clearContents();
            let items: Vec<_> = self.0.into_iter().map(ProtocolObject::<dyn NSPasteboardWriting>::from_retained).collect();
            if !items.is_empty() { pb.writeObjects(&NSArray::from_vec(items)); }
        }
    }
}
pub fn clip_count() -> isize { unsafe { NSPasteboard::generalPasteboard().changeCount() } }
pub fn clip_text() -> Option<String> {
    unsafe { NSPasteboard::generalPasteboard().stringForType(NSPasteboardTypeString).map(|s| s.to_string()) }
}
/// Only looks at the declared types, so macOS does not ask for clipboard access here.
pub fn clip_has_text() -> bool {
    unsafe { NSPasteboard::generalPasteboard().types().is_some_and(|t| t.containsObject(NSPasteboardTypeString)) }
}
pub fn clip_set(text: &str) -> isize {
    unsafe {
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        pb.setString_forType(&NSString::from_str(text), NSPasteboardTypeString);
        // clipboard managers skip entries with this type
        pb.setString_forType(ns_string!(""), ns_string!("org.nspasteboard.TransientType"));
        pb.changeCount()
    }
}

pub fn hide_app() {
    if let Some(m) = objc2_foundation::MainThreadMarker::new() { objc2_app_kit::NSApplication::sharedApplication(m).hide(None); }
}

fn agent_path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/LaunchAgents/local.layout-flip.plist"))
}
fn agent_plist() -> Option<String> {
    let exe = std::env::current_exe().ok()?.to_str()?.replace('&', "&amp;").replace('<', "&lt;");
    Some(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\"><dict>\n<key>Label</key><string>local.layout-flip</string>\n\
<key>ProgramArguments</key><array><string>{exe}</string><string>--hidden</string></array>\n\
<key>RunAtLoad</key><true/>\n<key>ProcessType</key><string>Interactive</string>\n</dict></plist>\n"))
}
/// On only when the login item starts this very copy of the app.
pub fn login_item() -> bool {
    agent_path().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|s| Some(s) == agent_plist())
}
pub fn set_login_item(on: bool) -> std::io::Result<()> {
    let bad = || std::io::Error::other("no home folder or app path");
    let path = agent_path().ok_or_else(bad)?;
    if !on { return std::fs::remove_file(path); }
    if let Some(d) = path.parent() { std::fs::create_dir_all(d)?; }
    std::fs::write(path, agent_plist().ok_or_else(bad)?)
}
