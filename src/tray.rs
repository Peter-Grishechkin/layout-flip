//! Menu bar icon: the app lives here, the window is for settings.
use crate::hook::{is_excluded, Shared};
use crate::{bare, settings, sys, word_listed};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{declare_class, msg_send_id, mutability, sel, ClassType, DeclaredClass};
use objc2_app_kit::{NSApplication, NSColorSpace, NSControlStateValueOff, NSControlStateValueOn, NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength};
use objc2_foundation::{MainThreadMarker, NSData, NSObject, NSObjectProtocol, NSSize, NSString};
use std::cell::RefCell;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

declare_class!(
    /// Receives the menu clicks and fills the menu before it opens.
    struct Actions;
    unsafe impl ClassType for Actions {
        type Super = NSObject;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "LayoutFlipActions";
    }
    impl DeclaredClass for Actions { type Ivars = Arc<Shared>; }
    unsafe impl NSObjectProtocol for Actions {}
    unsafe impl NSMenuDelegate for Actions {
        #[method(menuNeedsUpdate:)]
        fn menu_needs_update(&self, menu: &NSMenu) { self.fill(menu); }
    }
    unsafe impl Actions {
        #[method(togglePause:)]
        fn toggle_pause(&self, _s: Option<&AnyObject>) { self.ivars().autoswitch.fetch_xor(true, Relaxed); refresh(self.ivars()); }
        #[method(toggleApp:)]
        fn toggle_app(&self, _s: Option<&AnyObject>) {
            let (sh, app) = (self.ivars(), sys::front_app_names());
            let off = is_excluded(&app, &sh.ex_apps.lock().unwrap());
            sh.set_app_exception(&app, !off);
        }
        #[method(toggleWord:)]
        fn toggle_word(&self, _s: Option<&AnyObject>) {
            let Some(f) = self.ivars().recent.lock().unwrap().front().cloned() else { return };
            let off = word_listed(&self.ivars().ex_words.lock().unwrap(), &f.from);
            self.ivars().set_word_exception(bare(&f.from), !off);
        }
        #[method(openWindow:)]
        fn open_window(&self, _s: Option<&AnyObject>) { open_window(); }
        #[method(quitApp:)]
        fn quit(&self, _s: Option<&AnyObject>) {
            settings::save(self.ivars());
            unsafe { NSApplication::sharedApplication(MainThreadMarker::from(self)).terminate(None); }
        }
    }
);

impl Actions {
    fn fill(&self, menu: &NSMenu) {
        let (m, sh) = (MainThreadMarker::from(self), self.ivars());
        let add = |title: &str, action, key: &str, on: bool| unsafe {
            let item = NSMenuItem::initWithTitle_action_keyEquivalent(m.alloc(), &NSString::from_str(title), Some(action), &NSString::from_str(key));
            item.setTarget(Some(self));
            item.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
            menu.addItem(&item);
        };
        unsafe { menu.removeAllItems(); }
        if sh.running.load(Relaxed) {
            add("Исправлять автоматически", sel!(togglePause:), "", sh.autoswitch.load(Relaxed));
            // names are collected before the lists are locked: the hook locks them on this same thread
            let app = sys::front_app_names();
            if let Some(name) = app.first().filter(|n| *n != "Layout Flip") {
                let off = is_excluded(&app, &sh.ex_apps.lock().unwrap());
                add(&format!("Не работать в «{name}»"), sel!(toggleApp:), "", off);
            }
            let last = sh.recent.lock().unwrap().front().cloned();
            if let Some(f) = last {
                let off = word_listed(&sh.ex_words.lock().unwrap(), &f.from);
                menu.addItem(&NSMenuItem::separatorItem(m));
                add(&format!("Не исправлять «{}» на «{}»", f.from, f.to), sel!(toggleWord:), "", off);
            }
            menu.addItem(&NSMenuItem::separatorItem(m));
        }
        add(if sh.running.load(Relaxed) { "Открыть Layout Flip" } else { "Дать доступ…" }, sel!(openWindow:), "", false);
        add("Выйти", sel!(quitApp:), "q", false);
    }
}

thread_local! { static TRAY: RefCell<Option<(Retained<NSStatusItem>, Retained<Actions>)>> = const { RefCell::new(None) }; }

/// Call once the window library has started the application.
pub fn show(sh: &Arc<Shared>) {
    let Some(m) = MainThreadMarker::new() else { return };
    unsafe {
        let actions: Retained<Actions> = msg_send_id![super(m.alloc::<Actions>().set_ivars(sh.clone())), init];
        let menu = NSMenu::new(m);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*actions)));
        let status = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let (Some(b), Some(i)) = (status.button(m), NSImage::initWithData(m.alloc(), &NSData::with_bytes(include_bytes!("../assets/menubar.pdf")))) {
            i.setTemplate(true);
            i.setSize(NSSize::new(20.0, 18.0));
            b.setImage(Some(&i));
        }
        status.setMenu(Some(&menu));
        TRAY.with(|t| *t.borrow_mut() = Some((status, actions)));
        // the colours are sRGB; without this a wide-gamut screen shows them more vivid than the icon
        for w in NSApplication::sharedApplication(m).windows().iter() { w.setColorSpace(Some(&NSColorSpace::sRGBColorSpace())); }
    }
    refresh(sh);
}

/// The icon is dimmed while words are not being fixed; the tooltip says why.
pub fn refresh(sh: &Shared) {
    let Some(m) = MainThreadMarker::new() else { return };
    let (on, live) = (sh.autoswitch.load(Relaxed), sh.running.load(Relaxed));
    let tip = if !live { "Layout Flip: нужен доступ" } else if on { "Layout Flip: включено" } else { "Layout Flip: пауза" };
    TRAY.with(|t| if let Some(b) = t.borrow().as_ref().and_then(|(s, _)| unsafe { s.button(m) }) {
        unsafe { b.setAppearsDisabled(!(on && live)); b.setToolTip(Some(&NSString::from_str(tip))); }
    });
}

pub fn open_window() {
    let Some(m) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(m);
    unsafe { app.unhide(None); }
    #[allow(deprecated)] // the replacement may be refused when another app is in front
    app.activateIgnoringOtherApps(true);
    for w in app.windows().iter().filter(|w| unsafe { w.canBecomeMainWindow() }) { w.makeKeyAndOrderFront(None); }
}
