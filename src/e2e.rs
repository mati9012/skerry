use std::path::PathBuf;
use std::process::Command;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_app_kit::{NSDraggingInfo, NSEvent, NSEventModifierFlags, NSEventType, NSPasteboard, NSPasteboardWriting};
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{CGDisplayBounds, CGMainDisplayID, CGWarpMouseCursorPosition};
use objc2_foundation::{NSArray, NSString, NSURL};

use crate::island::{Act, Tab};
use crate::system::{Call, Event};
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
    with(|ui| ui.center(act)).flatten().unwrap_or_else(|| panic!("no button for {act:?}"))
}

fn press(act: Act) {
    warp(target(act));
    after(0.15, || {
        let (view, window) = with(|ui| ui.surface()).unwrap();
        for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind, CGPoint::ZERO, NSEventModifierFlags(0), 0.0, window, None, 0, 1, 1.0,
            )
            .unwrap();
            if kind == NSEventType::LeftMouseDown { view.mouseDown(&event) } else { view.mouseUp(&event) }
        }
    });
}

fn shot(name: &str) {
    let folder = std::env::var("SKERRY_SHOTS").unwrap_or_else(|_| "/tmp".into());
    let _ = Command::new("screencapture").args(["-x", "-R", "456,0,600,190", &format!("{folder}/e-{name}.png")]).spawn();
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
    with(|ui| ui.files()).unwrap()
}

fn drag(paths: &[PathBuf]) -> Retained<Drag> {
    let board = NSPasteboard::pasteboardWithUniqueName();
    let urls: Vec<_> = paths
        .iter()
        .map(|path| ProtocolObject::<dyn NSPasteboardWriting>::from_retained(NSURL::fileURLWithPath(&NSString::from_str(path.to_str().unwrap()))))
        .collect();
    board.clearContents();
    board.writeObjects(&NSArray::from_retained_slice(&urls));
    unsafe { msg_send![super(Drag::alloc().set_ivars(board)), init] }
}

pub fn run() {
    let folder = std::env::temp_dir().join(format!("skerry-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let paths: Vec<_> = (0..6).map(|index| folder.join(format!("plik {index}.txt"))).collect();
    for path in &paths {
        std::fs::write(path, "skerry").unwrap();
    }
    let start = NSEvent::mouseLocation();
    let away = with(|ui| ui.away()).unwrap();
    let mut time = 1.0;
    let mut step = |delay: f64, work: Box<dyn FnOnce() + Send>| {
        time += delay;
        after(time, work);
    };
    step(0.0, Box::new(move || {
        with(|ui| ui.files().is_empty()).filter(|empty| *empty).expect("the shelf must be empty");
        warp(away);
    }));
    step(0.5, Box::new(|| {
        check("starts closed", open().is_none());
        warp(with(|ui| ui.notch_center()).unwrap());
    }));
    step(0.12, Box::new(|| shot("hover")));
    step(0.9, Box::new(|| {
        check("hover opens the island", open().is_some());
        press(Act::Open(Tab::Shelf));
    }));
    step(0.6, Box::new(|| {
        check("the shelf tab opens", open() == Some(Tab::Shelf));
        shot("empty-shelf");
    }));
    step(0.4, Box::new(move || warp(away)));
    step(0.9, Box::new(move || {
        check("leaving closes the island", open().is_none());
        warp(with(|ui| ui.notch_center()).unwrap());
        let (view, _) = with(|ui| ui.surface()).unwrap();
        let info = drag(&paths);
        let info: &ProtocolObject<dyn NSDraggingInfo> = unsafe { &*(Retained::as_ptr(&info).cast()) };
        let operation: usize = unsafe { msg_send![&view, draggingEntered: info] };
        check("a dragged file is accepted", operation == 1);
        check("dragging opens the shelf", open() == Some(Tab::Shelf));
        let dropped: bool = unsafe { msg_send![&view, performDragOperation: info] };
        check("dropped files land on the shelf", dropped && files().len() == 6);
    }));
    step(1.4, Box::new(|| {
        shot("shelf");
        press(Act::Remove(1));
    }));
    step(0.5, Box::new(|| {
        check("one file is removed", files().len() == 5);
        with(|ui| ui.scroll(-400.0, 0.0, true, true));
    }));
    step(0.5, Box::new(|| {
        shot("scrolled");
        press(Act::Clear);
    }));
    let kept = folder.clone();
    step(0.5, Box::new(move || {
        check("the shelf clears", files().is_empty());
        check("originals stay on disk", std::fs::read_dir(&kept).unwrap().count() == 6);
        std::fs::remove_dir_all(&kept).unwrap();
        with(|ui| ui.event(Event::Call(Some(Call { pid: std::process::id() as i32, name: "Test".into() }))));
        warp(away);
    }));
    step(1.4, Box::new(|| {
        shot("call");
        with(|ui| ui.event(Event::Locked(true)));
        warp(with(|ui| ui.notch_center()).unwrap());
    }));
    step(0.12, Box::new(|| shot("lock")));
    step(0.9, Box::new(|| {
        shot("locked-open");
        check("only music opens on the lock screen", open() == Some(Tab::Music));
        with(|ui| ui.perform(Act::Open(Tab::Shelf)));
        check("the shelf stays shut on the lock screen", open() == Some(Tab::Music));
        let (view, _) = with(|ui| ui.surface()).unwrap();
        let none: Option<&AnyObject> = None;
        let operation: usize = unsafe { msg_send![&view, draggingEntered: none] };
        check("files are refused on the lock screen", operation == 0);
        with(|ui| ui.event(Event::Locked(false)));
        with(|ui| ui.event(Event::Call(None)));
        warp(start_point());
    }));
    step(0.6, Box::new(move || {
        warp(start);
        println!("ok   finished");
        std::process::exit(0);
    }));
}

fn start_point() -> CGPoint {
    with(|ui| ui.away()).unwrap()
}
