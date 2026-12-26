mod calendar;
mod claude;
mod clips;
#[cfg(feature = "e2e")]
mod e2e;
mod island;
mod layers;
mod levels;
mod lock;
mod lyrics;
mod media;
mod net;
mod scenes;
mod settings;
mod shelf;
mod surface;
mod system;
mod update;
mod view;

use std::cell::RefCell;
use std::sync::LazyLock;
use std::time::Duration;

use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy,
    NSApplicationDidChangeScreenParametersNotification, NSControlStateValueOn, NSEvent, NSMenu,
    NSMenuItem, NSRunningApplication, NSView, NSWorkspace, NSWorkspaceDidWakeNotification,
};
use objc2_foundation::{
    NSBundle, NSDistributedNotificationCenter, NSLocale, NSNotificationCenter, NSObject, NSString,
    ns_string,
};
use objc2_service_management::{SMAppService, SMAppServiceStatus};

use island::Island;
use settings::Key;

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

type Choice = Box<dyn Fn()>;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SkerryMenu"]
    #[ivars = RefCell<Vec<Choice>>]
    struct Menu;

    impl Menu {
        #[unsafe(method(choose:))]
        fn choose(&self, item: &NSMenuItem) {
            if let Some(choice) = self.ivars().borrow().get(item.tag() as usize) {
                choice();
            }
        }
    }
);

impl Menu {
    fn add(&self, menu: &NSMenu, title: &str, checked: bool, choice: impl Fn() + 'static) {
        let mut choices = self.ivars().borrow_mut();
        let item = unsafe {
            menu.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(title),
                Some(sel!(choose:)),
                ns_string!(""),
            )
        };
        unsafe { item.setTarget(Some(self)) };
        item.setTag(choices.len() as isize);
        if checked {
            item.setState(NSControlStateValueOn);
        }
        choices.push(Box::new(choice));
    }

    fn switch(&self, menu: &NSMenu, title: &str, key: Key) {
        self.add(menu, title, settings::on(key), move || {
            settings::toggle(key);
            match key {
                Key::Clips => {
                    with(Island::forget_copies);
                    clips::watch();
                }
                Key::Updates if settings::on(key) => update::check(false),
                _ => {}
            }
            rearrange();
        });
    }

    fn submenu(&self, menu: &NSMenu, title: &str) -> Retained<NSMenu> {
        let title = NSString::from_str(title);
        let inner = NSMenu::initWithTitle(NSMenu::alloc(self.mtm()), &title);
        let item =
            unsafe { menu.addItemWithTitle_action_keyEquivalent(&title, None, ns_string!("")) };
        item.setSubmenu(Some(&inner));
        inner
    }
}

fn rearrange() {
    if let Some(mtm) = MainThreadMarker::new() {
        with(|ui| ui.arrange(mtm));
    }
}

fn toggle_login() {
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

pub fn menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    let target: Retained<Menu> =
        unsafe { msg_send![super(Menu::alloc(mtm).set_ivars(RefCell::default())), init] };
    MENU.set(Some(target.clone()));

    if let Some(update) = with(|ui| ui.update.clone()).flatten() {
        let title = format!("{} Skerry {}", t("Pobierz", "Download"), update.version);
        target.add(&menu, &title, false, move || net::open(&update.url));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
    }

    let look = target.submenu(&menu, t("Wygląd i gesty", "Look and Gestures"));
    for (size, title) in [
        t("Normalna", "Regular"),
        t("Większa", "Larger"),
        t("Największa", "Largest"),
    ]
    .into_iter()
    .enumerate()
    {
        target.add(&look, title, settings::size() == size as isize, move || {
            settings::set_size(size as isize);
            rearrange();
        });
    }
    look.addItem(&NSMenuItem::separatorItem(mtm));
    target.switch(
        &look,
        t("Na wszystkich ekranach", "On All Displays"),
        Key::AllScreens,
    );
    target.switch(
        &look,
        t("Otwieraj po najechaniu", "Open on Hover"),
        Key::Hover,
    );
    target.switch(
        &look,
        t("Wibracje gładzika", "Trackpad Haptics"),
        Key::Haptics,
    );
    target.switch(
        &look,
        t(
            "Przesuń palcami, aby zmienić utwór",
            "Swipe to Change the Song",
        ),
        Key::Swipe,
    );

    let parts = target.submenu(&menu, t("Funkcje", "Features"));
    target.switch(
        &parts,
        t("Głośność i jasność", "Volume and Brightness"),
        Key::Levels,
    );
    target.switch(
        &parts,
        t("Teksty piosenek (z lrclib.net)", "Lyrics (from lrclib.net)"),
        Key::Lyrics,
    );
    target.switch(
        &parts,
        t("Historia kopiowania", "Clipboard History"),
        Key::Clips,
    );
    let connected = claude::connected();
    target.add(
        &parts,
        t("Zgody Claude Code", "Claude Code Approvals"),
        connected,
        move || {
            if !claude::connect(!connected) {
                eprintln!("skerry: could not change the Claude Code settings");
            }
        },
    );
    if !levels::allowed() || !system::focus_readable() {
        let access = target.submenu(&menu, t("Uprawnienia", "Permissions"));
        if !levels::allowed() {
            let title = t(
                "Ukryj systemowy pasek głośności (Dostępność)…",
                "Hide the System Volume Bar (Accessibility)…",
            );
            target.add(&access, title, false, levels::ask);
        }
        if !system::focus_readable() {
            let title = t(
                "Pokazuj tryb skupienia (pełny dostęp do dysku)…",
                "Show Focus (Full Disk Access)…",
            );
            target.add(&access, title, false, || {
                net::open(
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles",
                );
            });
        }
    }

    menu.addItem(&NSMenuItem::separatorItem(mtm));
    let login = unsafe { SMAppService::mainAppService().status() } == SMAppServiceStatus::Enabled;
    target.add(
        &menu,
        t("Uruchamiaj przy logowaniu", "Open at Login"),
        login,
        toggle_login,
    );
    target.switch(
        &menu,
        t(
            "Sprawdzaj aktualizacje codziennie",
            "Check for Updates Daily",
        ),
        Key::Updates,
    );
    target.add(
        &menu,
        t("Sprawdź aktualizacje teraz", "Check for Updates Now"),
        false,
        || update::check(true),
    );
    target.add(&menu, t("Pokaz", "Demo"), false, || {
        with(|ui| ui.demo(0));
    });
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    let quit = NSString::from_str(t("Zakończ Skerry", "Quit Skerry"));
    unsafe {
        menu.addItemWithTitle_action_keyEquivalent(&quit, Some(sel!(terminate:)), ns_string!(""))
    };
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

fn replace_older_copy() {
    let Some(id) = NSBundle::mainBundle().bundleIdentifier() else {
        return;
    };
    let me = std::process::id() as i32;
    for app in NSRunningApplication::runningApplicationsWithBundleIdentifier(&id) {
        if app.processIdentifier() != me {
            app.terminate();
        }
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("claude-hook") {
        return claude::hook();
    }
    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    replace_older_copy();
    ISLAND.set(Some(Island::new(mtm)));
    with(Island::start_player);
    system::start(|event| {
        with(|ui| ui.event(event));
    });
    calendar::watch();
    if !cfg!(feature = "e2e") && calendar::access() == calendar::Access::Unasked {
        calendar::ask();
    }
    clips::watch();
    levels::watch();
    claude::listen();

    let center = NSNotificationCenter::defaultCenter();
    system::observe(
        &center,
        unsafe { NSApplicationDidChangeScreenParametersNotification },
        rearrange,
    );
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    system::observe(
        &workspace,
        unsafe { NSWorkspaceDidWakeNotification },
        || {
            with(Island::meetings_changed);
        },
    );
    let trust = NSString::from_str("com.apple.accessibility.api");
    system::observe(
        &NSDistributedNotificationCenter::defaultCenter(),
        &trust,
        || after(0.5, levels::watch),
    );

    after(20.0, update::watch);
    if std::env::args().any(|argument| argument == "--demo") {
        after(1.0, || {
            with(|ui| ui.demo(0));
        });
    }
    #[cfg(feature = "e2e")]
    e2e::run();
    app.run();
}
