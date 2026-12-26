use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_app_kit::{
    NSDraggingInfo, NSEvent, NSEventModifierFlags, NSEventType, NSPasteboard, NSPasteboardWriting,
};
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{CGDisplayBounds, CGMainDisplayID, CGWarpMouseCursorPosition};
use objc2_foundation::{NSArray, NSString, NSURL};

use serde_json::json;

use crate::calendar::Meeting;
use crate::island::{Tab, now};
use crate::layers::{BLUE, ORANGE};
use crate::media;
use crate::scenes::Act;
use crate::settings::{self, Key};
use crate::system::{Call, Event};
use crate::t;
use crate::update::Update;
use crate::{after, with};

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "SkerryFakeDrag"]
    #[ivars = Retained<NSPasteboard>]
    struct Drag;

    impl Drag {
        #[unsafe(method(draggingPasteboard))]
        fn pasteboard(&self) -> *mut NSPasteboard {
            Retained::autorelease_return(self.ivars().clone())
        }
    }
);

fn warp(point: CGPoint) {
    let height = CGDisplayBounds(CGMainDisplayID()).size.height;
    CGWarpMouseCursorPosition(CGPoint::new(point.x, height - point.y));
}

fn target(act: Act) -> CGPoint {
    with(|ui| {
        let surface = ui.surface();
        let area = surface.scene.hits.iter().find(|hit| hit.act == act)?.area;
        let top = surface.place.top;
        Some(CGPoint::new(
            top.x + area.origin.x + area.size.width / 2.0,
            top.y + area.origin.y + area.size.height / 2.0,
        ))
    })
    .flatten()
    .unwrap_or_else(|| panic!("no button for {act:?}"))
}

fn press(act: Act) {
    warp(target(act));
    after(0.15, || {
        let (view, window) = with(|ui| ui.surface().window()).unwrap();
        for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind, CGPoint::ZERO, NSEventModifierFlags(0), 0.0, window, None, 0, 1, 1.0,
            )
            .unwrap();
            if kind == NSEventType::LeftMouseDown {
                view.mouseDown(&event)
            } else {
                view.mouseUp(&event)
            }
        }
    });
}

fn shot(name: &str) {
    let folder = std::env::var("SKERRY_SHOTS").unwrap_or_else(|_| "/tmp".into());
    let _ = Command::new("screencapture")
        .args([
            "-x",
            "-R",
            "426,0,660,240",
            &format!("{folder}/e-{name}.png"),
        ])
        .status();
}

fn check(name: &str, passed: bool) {
    println!("{} {name}", if passed { "ok  " } else { "FAIL" });
    if !passed {
        shot("failure");
        std::process::exit(1);
    }
}

fn open() -> Option<Tab> {
    with(|ui| ui.opened()).unwrap()
}

fn files() -> Vec<PathBuf> {
    with(|ui| {
        ui.shelf
            .items
            .iter()
            .map(|item| item.path.clone())
            .collect()
    })
    .unwrap()
}

fn drag(paths: &[PathBuf]) -> Retained<Drag> {
    let board = NSPasteboard::pasteboardWithUniqueName();
    let urls: Vec<_> = paths
        .iter()
        .map(|path| {
            ProtocolObject::<dyn NSPasteboardWriting>::from_retained(NSURL::fileURLWithPath(
                &NSString::from_str(path.to_str().unwrap()),
            ))
        })
        .collect();
    board.clearContents();
    board.writeObjects(&NSArray::from_retained_slice(&urls));
    unsafe { msg_send![super(Drag::alloc().set_ivars(board)), init] }
}

type Step = (f64, Box<dyn FnOnce() + Send>);

fn flip() {
    let tabs = [Tab::Music, Tab::Timer, Tab::Calendar, Tab::Shelf];
    for (index, tab) in tabs.into_iter().enumerate() {
        after(1.0 + 1.5 * index as f64, move || {
            with(|ui| ui.perform(Act::Open(tab)));
        });
    }
    after(7.0, || std::process::exit(0));
}

fn listen() {
    after(1.0, || {
        with(|ui| ui.perform(Act::Open(Tab::Music)));
    });
    after(3.0, || {
        shot("lyrics");
        check("lyrics appear", with(|ui| ui.lines().is_some()).unwrap());
        with(|ui| ui.perform(Act::Shuffle));
        with(|ui| ui.perform(Act::Repeat));
        with(|ui| ui.perform(Act::Command(media::LIKE)));
    });
    after(4.5, || {
        shot("modes");
        let modes = with(|ui| {
            ui.media
                .as_ref()
                .map(|media| (media.shuffle, media.repeat, media.liked))
        })
        .flatten();
        check(
            "shuffle and repeat reach the player",
            modes == Some((Some(3), Some(3), Some(true))),
        );
        std::process::exit(0);
    });
}

fn next(mut steps: VecDeque<Step>) {
    if let Some((delay, work)) = steps.pop_front() {
        after(delay, move || {
            work();
            next(steps);
        });
    }
}

static HOOK: Mutex<Option<Child>> = Mutex::new(None);

pub fn run() {
    if std::env::args().any(|argument| argument == "flip") {
        return flip();
    }
    if std::env::args().any(|argument| argument == "music") {
        return listen();
    }
    let folder = std::env::temp_dir().join(format!("skerry-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let paths: Vec<_> = (0..6)
        .map(|index| folder.join(format!("plik {index}.txt")))
        .collect();
    for path in &paths {
        std::fs::write(path, "skerry").unwrap();
    }
    let start = NSEvent::mouseLocation();
    let away = away();
    let mut steps: VecDeque<Step> = VecDeque::new();
    let mut step = |delay: f64, work: Box<dyn FnOnce() + Send>| steps.push_back((delay, work));
    step(
        1.0,
        Box::new(move || {
            assert!(files().is_empty(), "the shelf must be empty");
            warp(away);
        }),
    );
    step(
        0.5,
        Box::new(|| {
            check("starts closed", open().is_none());
            warp(notch());
        }),
    );
    step(0.12, Box::new(|| shot("hover")));
    step(
        0.9,
        Box::new(|| {
            check("hover opens the island", open().is_some());
            press(Act::Open(Tab::Shelf));
        }),
    );
    step(
        0.6,
        Box::new(|| {
            check("the shelf tab opens", open() == Some(Tab::Shelf));
            shot("empty-shelf");
        }),
    );
    step(0.4, Box::new(move || warp(away)));
    step(
        0.9,
        Box::new(move || {
            check("leaving closes the island", open().is_none());
            warp(notch());
            let (view, _) = with(|ui| ui.surface().window()).unwrap();
            let info = drag(&paths);
            let info: &ProtocolObject<dyn NSDraggingInfo> =
                unsafe { &*(Retained::as_ptr(&info).cast()) };
            let operation: usize = unsafe { msg_send![&view, draggingEntered: info] };
            check("a dragged file is accepted", operation == 1);
            check("dragging opens the shelf", open() == Some(Tab::Shelf));
            let dropped: bool = unsafe { msg_send![&view, performDragOperation: info] };
            check(
                "dropped files land on the shelf",
                dropped && files().len() == 6,
            );
        }),
    );
    step(
        1.4,
        Box::new(|| {
            shot("shelf");
            press(Act::Remove(1));
        }),
    );
    step(
        0.5,
        Box::new(|| {
            check("one file is removed", files().len() == 5);
            with(|ui| ui.scroll(-400.0, 0.0, true, true));
        }),
    );
    step(
        0.5,
        Box::new(|| {
            shot("scrolled");
            press(Act::Clear);
        }),
    );
    let kept = folder.clone();
    step(
        0.5,
        Box::new(move || {
            check("the shelf clears", files().is_empty());
            check(
                "originals stay on disk",
                std::fs::read_dir(&kept).unwrap().count() == 6,
            );
            std::fs::remove_dir_all(&kept).unwrap();
            with(|ui| {
                ui.event(Event::Call(Some(Call {
                    pid: std::process::id() as i32,
                    name: "Test".into(),
                })))
            });
            warp(away);
        }),
    );
    step(
        1.4,
        Box::new(|| {
            shot("call");
            with(|ui| ui.event(Event::Locked(true)));
            warp(notch());
        }),
    );
    step(0.12, Box::new(|| shot("lock")));
    step(
        0.9,
        Box::new(|| {
            shot("locked-open");
            check(
                "only music opens on the lock screen",
                open() == Some(Tab::Music),
            );
            with(|ui| ui.perform(Act::Open(Tab::Shelf)));
            check(
                "the shelf stays shut on the lock screen",
                open() == Some(Tab::Music),
            );
            let (view, _) = with(|ui| ui.surface().window()).unwrap();
            let none: Option<&AnyObject> = None;
            let operation: usize = unsafe { msg_send![&view, draggingEntered: none] };
            check("files are refused on the lock screen", operation == 0);
            with(|ui| ui.event(Event::Locked(false)));
            with(|ui| ui.event(Event::Call(None)));
        }),
    );
    step(0.2, Box::new(move || warp(away)));
    step(
        0.8,
        Box::new(|| {
            with(|ui| ui.event(Event::Volume(0.4, false)));
            with(|ui| ui.event(Event::Volume(0.5, false)));
        }),
    );
    step(0.6, Box::new(|| shot("volume")));
    step(
        1.0,
        Box::new(|| {
            with(|ui| ui.perform(Act::Open(Tab::Timer)));
            with(|ui| ui.perform(Act::Minutes(25)));
        }),
    );
    step(
        0.6,
        Box::new(|| {
            shot("timer");
            press(Act::TimerStart);
        }),
    );
    step(
        0.7,
        Box::new(|| {
            shot("timer-running");
            check(
                "the timer runs",
                with(|ui| ui.timer.is_some_and(|timer| timer.left() > 1490.0)).unwrap(),
            );
            press(Act::TimerPause);
        }),
    );
    step(
        0.6,
        Box::new(|| {
            check(
                "the timer pauses",
                with(|ui| ui.timer.unwrap().paused.is_some()).unwrap(),
            );
            with(|ui| ui.set_timer(1.0));
        }),
    );
    step(
        1.5,
        Box::new(|| {
            check(
                "the timer rings",
                with(|ui| ui.timer.is_none() && ui.notice.is_some()).unwrap(),
            );
            shot("timer-done");
            let meeting = |title: &str, start: f64, tint, link: Option<&str>| Meeting {
                title: title.into(),
                start: now() + start,
                end: now() + start + 1800.0,
                tint,
                link: link.map(Into::into),
            };
            with(|ui| {
                ui.perform(Act::Open(Tab::Calendar));
                ui.plan(vec![
                    meeting(
                        t("Standup zespołu", "Team standup"),
                        -60.0,
                        BLUE,
                        Some("https://meet.google.com/abc"),
                    ),
                    meeting(
                        t("Przegląd projektu Skerry", "Skerry design review"),
                        4000.0,
                        ORANGE,
                        None,
                    ),
                ]);
            });
        }),
    );
    step(
        0.6,
        Box::new(|| {
            shot("calendar");
            let clips = settings::on(Key::Clips);
            with(|ui| {
                ui.plan(Vec::new());
                ui.copied(t("Kup mleko i kawę", "Buy milk and coffee").into());
                ui.copied("https://github.com/mati9012/skerry".into());
                ui.perform(Act::Open(Tab::Clips))
            });
            check("clipboard history is off until asked for", !clips);
        }),
    );
    step(
        0.6,
        Box::new(|| {
            shot("clips");
            with(|ui| ui.perform(Act::Clear));
            check(
                "clipboard history clears",
                with(|ui| ui.clips.is_empty()).unwrap(),
            );
            *HOOK.lock().unwrap() = Some(ask_claude("git push origin main"));
        }),
    );
    step(
        1.0,
        Box::new(|| {
            check(
                "a Claude request opens the island",
                open() == Some(Tab::Claude),
            );
            shot("claude");
            press(Act::Claude(Some(true)));
        }),
    );
    step(
        0.5,
        Box::new(|| {
            let output = answer(HOOK.lock().unwrap().take().unwrap());
            check(
                "allowing reaches Claude Code",
                output.contains(r#""behavior":"allow""#),
            );
            *HOOK.lock().unwrap() = Some(ask_claude(&"rm ".repeat(200)));
        }),
    );
    step(
        1.0,
        Box::new(|| {
            shot("claude-long");
            let choices = with(|ui| {
                ui.surface()
                    .scene
                    .hits
                    .iter()
                    .any(|hit| hit.act == Act::Claude(Some(true)))
            })
            .unwrap();
            check("a command that does not fit cannot be allowed", !choices);
            press(Act::Claude(None));
        }),
    );
    step(
        0.5,
        Box::new(|| {
            let output = answer(HOOK.lock().unwrap().take().unwrap());
            check("the terminal gets to ask instead", output.is_empty());
            *HOOK.lock().unwrap() = Some(ask_claude("ls"));
        }),
    );
    step(
        0.6,
        Box::new(|| {
            HOOK.lock().unwrap().as_mut().unwrap().kill().unwrap();
        }),
    );
    step(
        0.3,
        Box::new(|| {
            check(
                "an abandoned request disappears",
                with(|ui| ui.requests.is_empty()).unwrap() && open().is_none(),
            );
            settings::set_size(2);
            with(|ui| ui.perform(Act::Open(Tab::Timer)));
        }),
    );
    step(
        0.6,
        Box::new(|| {
            shot("largest");
            settings::set_size(0);
            with(|ui| ui.mouse_exited(0));
            let version = "9.9.9".into();
            let url = "https://github.com/mati9012/skerry/releases".into();
            with(|ui| ui.update_found(Some(Update { version, url }), false, true));
        }),
    );
    step(
        0.8,
        Box::new(|| {
            shot("update");
            with(|ui| ui.perform(Act::Open(Tab::Music)));
        }),
    );
    step(
        0.6,
        Box::new(|| {
            shot("update-open");
            let offered = with(|ui| {
                ui.surface()
                    .scene
                    .hits
                    .iter()
                    .any(|hit| hit.act == Act::Download)
            })
            .unwrap();
            check("a new version offers a download", offered);
        }),
    );
    step(
        0.6,
        Box::new(move || {
            warp(start);
            println!("ok   finished");
            std::process::exit(0);
        }),
    );
    next(steps);
}

fn notch() -> CGPoint {
    let place = with(|ui| ui.surface().place).unwrap();
    CGPoint::new(place.top.x + 20.0, place.top.y - place.notch.height / 2.0)
}

fn away() -> CGPoint {
    let place = with(|ui| ui.surface().place).unwrap();
    CGPoint::new(place.top.x, place.top.y - 500.0)
}

fn ask_claude(command: &str) -> Child {
    let mut hook = Command::new(std::env::current_exe().unwrap())
        .arg("claude-hook")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let request =
        json!({"tool_name": "Bash", "cwd": "/tmp/shop", "tool_input": {"command": command}});
    write!(hook.stdin.take().unwrap(), "{request}").unwrap();
    hook
}

fn answer(hook: Child) -> String {
    String::from_utf8(hook.wait_with_output().unwrap().stdout).unwrap()
}
