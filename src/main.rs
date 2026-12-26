#[cfg(feature = "e2e")]
mod e2e;
mod island;
mod layers;
mod lock;
mod media;
mod shelf;
mod system;
mod view;

use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::LazyLock;
use std::time::Duration;

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDidChangeScreenParametersNotification,
    NSControlStateValueOn, NSEvent, NSMenu, NSMenuItem, NSView, NSWorkspace,
};
use objc2_foundation::{
    NSLocale, NSNotification, NSNotificationCenter, NSObject, NSString, NSURL, ns_string,
};
use objc2_service_management::{SMAppService, SMAppServiceStatus};

use island::Island;

thread_local! {
    static ISLAND: RefCell<Option<Island>> = const { RefCell::new(None) };
    static MENU: RefCell<Option<Retained<Menu>>> = const { RefCell::new(None) };
}

pub fn with<T>(work: impl FnOnce(&mut Island) -> T) -> Option<T> {
    ISLAND.with_borrow_mut(|island| island.as_mut().map(work))
}

pub fn post(work: impl FnOnce(&mut Island) + Send + 'static) {
    DispatchQueue::main().exec_async(move || {
        with(work);
    });
}

pub fn after(seconds: f64, work: impl FnOnce() + Send + 'static) {
    if let Ok(when) = DispatchTime::try_from(Duration::from_secs_f64(seconds)) {
        let _ = DispatchQueue::main().after(when, work);
    }
}

static POLISH: LazyLock<bool> = LazyLock::new(|| {
    NSLocale::preferredLanguages()
        .firstObject()
        .is_some_and(|language| language.to_string().starts_with("pl"))
});

pub fn t(polish: &'static str, english: &'static str) -> &'static str {
    if *POLISH { polish } else { english }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SkerryMenu"]
    struct Menu;

    impl Menu {
        #[unsafe(method(login:))]
        fn login(&self, _: Option<&AnyObject>) {
            let service = unsafe { SMAppService::mainAppService() };
            let result = unsafe {
                if service.status() == SMAppServiceStatus::Enabled {
                    service.unregisterAndReturnError()
                } else {
                    service.registerAndReturnError()
                }
            };
            if let Err(error) = result {
                eprintln!("skerry: login item: {}", error.localizedDescription());
            }
        }

        #[unsafe(method(focus:))]
        fn focus(&self, _: Option<&AnyObject>) {
            let page = ns_string!("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles");
            if let Some(url) = NSURL::URLWithString(page) {
                NSWorkspace::sharedWorkspace().openURL(&url);
            }
        }

        #[unsafe(method(demo:))]
        fn demo(&self, _: Option<&AnyObject>) {
            with(|ui| ui.demo(0));
        }
    }
);

pub fn menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    let target = MENU.with_borrow_mut(|target| {
        target
            .get_or_insert_with(|| unsafe { msg_send![Menu::alloc(mtm), init] })
            .clone()
    });
    let add = |title: &str, action, target: Option<&AnyObject>| {
        let item = unsafe {
            menu.addItemWithTitle_action_keyEquivalent(&NSString::from_str(title), Some(action), ns_string!(""))
        };
        unsafe { item.setTarget(target) };
        item
    };
    let login: Retained<NSMenuItem> = add(t("Uruchamiaj przy logowaniu", "Open at Login"), sel!(login:), Some(&target));
    if unsafe { SMAppService::mainAppService().status() } == SMAppServiceStatus::Enabled {
        login.setState(NSControlStateValueOn);
    }
    if !system::focus_readable() {
        add(
            t("Pokazuj tryb skupienia (pełny dostęp do dysku)…", "Show Focus (Full Disk Access)…"),
            sel!(focus:),
            Some(&target),
        );
    }
    add(t("Pokaz", "Demo"), sel!(demo:), Some(&target));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    add(t("Zakończ Skerry", "Quit Skerry"), sel!(terminate:), None);
    menu
}

pub fn show_menu(origin: Option<(&NSEvent, &NSView)>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let menu = menu(mtm);
    match origin {
        Some((event, view)) => NSMenu::popUpContextMenu_withEvent_forView(&menu, event, view),
        None => {
            menu.popUpMenuPositioningItem_atLocation_inView(None, NSEvent::mouseLocation(), None);
        }
    }
}

fn main() {
    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    ISLAND.set(Some(Island::new(mtm)));
    with(|ui| {
        ui.update();
        ui.start_player();
    });
    system::start(|event| {
        with(|ui| ui.event(event));
    });

    let resized = RcBlock::new(move |_: NonNull<NSNotification>| {
        with(|ui| ui.screens_changed(mtm));
    });
    let _token = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSApplicationDidChangeScreenParametersNotification),
            None,
            None,
            &resized,
        )
    };
    if std::env::args().any(|argument| argument == "--demo") {
        after(1.0, || {
            with(|ui| ui.demo(0));
        });
    }
    #[cfg(feature = "e2e")]
    e2e::run();
    app.run();
}
