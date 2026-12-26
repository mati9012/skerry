use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{
    AnyThread, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSAccessibilityElement, NSDragOperation,
    NSDraggingContext, NSDraggingDestination, NSDraggingInfo, NSDraggingItem, NSDraggingSession,
    NSDraggingSource, NSEvent, NSEventPhase, NSFilePromiseReceiver, NSImage, NSMenu,
    NSPasteboardTypeFileURL, NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSFileManager, NSObjectProtocol, NSOperationQueue, NSString,
    NSURL,
};

use crate::island::airdrop;
use crate::scenes::{Act, Hit};
use crate::{shelf, with};

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "SkerryBackdrop"]
    pub struct Backdrop;

    impl Backdrop {}
);

impl Backdrop {
    pub fn new(mtm: MainThreadMarker) -> Retained<Backdrop> {
        unsafe { msg_send![Backdrop::alloc(mtm), init] }
    }
}

define_class!(
    #[unsafe(super(NSAccessibilityElement))]
    #[name = "SkerryButton"]
    #[ivars = Cell<Option<Act>>]
    pub struct Button;

    impl Button {
        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> Bool {
            if let Some(act) = self.ivars().get()
                && let Some(Act::Menu) = with(|ui| ui.perform(act)).flatten()
            {
                crate::show_menu(None);
            }
            Bool::YES
        }
    }
);

#[derive(Default)]
pub struct Press {
    surface: Cell<usize>,
    item: RefCell<Option<(Retained<NSURL>, Retained<NSImage>)>>,
    start: Cell<CGPoint>,
    dragged: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "SkerrySensor"]
    #[ivars = Press]
    pub struct Sensor;

    unsafe impl NSObjectProtocol for Sensor {}

    impl Sensor {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _: &NSEvent) {
            with(|ui| ui.mouse_entered(self.ivars().surface.get()));
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _: &NSEvent) {
            with(|ui| ui.mouse_exited(self.ivars().surface.get()));
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, _: &NSEvent) {
            with(|ui| ui.mouse_moved());
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _: &NSEvent) {
            let press = self.ivars();
            press.start.set(NSEvent::mouseLocation());
            press.dragged.set(false);
            press.item.replace(with(|ui| ui.pressed_item()).flatten());
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let press = self.ivars();
            let (start, now) = (press.start.get(), NSEvent::mouseLocation());
            if (now.x - start.x).hypot(now.y - start.y) < 4.0 {
                return;
            }
            press.dragged.set(true);
            let Some((url, icon)) = press.item.take() else {
                return;
            };
            with(|ui| ui.drag_out(true));
            let writer = ProtocolObject::from_ref(&*url);
            let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), writer);
            let point = self.convertPoint_fromView(event.locationInWindow(), None);
            let frame = CGRect::new(CGPoint::new(point.x - 24.0, point.y - 24.0), CGSize::new(48.0, 48.0));
            unsafe { item.setDraggingFrame_contents(frame, Some(&icon)) };
            self.beginDraggingSessionWithItems_event_source(
                &NSArray::from_retained_slice(&[item]),
                event,
                ProtocolObject::from_ref(self),
            );
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.ivars().item.replace(None);
            if self.ivars().dragged.get() {
                return;
            }
            if let Some(Act::Menu) = with(|ui| ui.click()).flatten() {
                crate::show_menu(Some((event, self)));
            }
        }

        #[unsafe(method(menuForEvent:))]
        fn menu(&self, _: &NSEvent) -> *mut NSMenu {
            if with(|ui| ui.locked).unwrap_or(true) {
                return std::ptr::null_mut();
            }
            Retained::autorelease_return(crate::menu(self.mtm()))
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll(&self, event: &NSEvent) {
            if !event.momentumPhase().is_empty() && event.phase().is_empty() {
                return;
            }
            let phase = event.phase();
            with(|ui| {
                ui.scroll(
                    event.scrollingDeltaX(),
                    event.scrollingDeltaY(),
                    phase.contains(NSEventPhase::Began),
                    phase.contains(NSEventPhase::Ended) || phase.contains(NSEventPhase::Cancelled),
                )
            });
        }
    }

    unsafe impl NSDraggingSource for Sensor {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn operations(&self, _: &NSDraggingSession, _: NSDraggingContext) -> NSDragOperation {
            NSDragOperation::Copy | NSDragOperation::Generic
        }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, _: &NSDraggingSession, _: CGPoint, _: NSDragOperation) {
            with(|ui| ui.drag_out(false));
        }
    }

    unsafe impl NSDraggingDestination for Sensor {
        #[unsafe(method(draggingEntered:))]
        fn dragging_entered(&self, _: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            if with(|ui| ui.drag_entered(self.ivars().surface.get())).unwrap_or(false) {
                NSDragOperation::Copy
            } else {
                NSDragOperation::None
            }
        }

        #[unsafe(method(draggingExited:))]
        fn dragging_exited(&self, _: Option<&ProtocolObject<dyn NSDraggingInfo>>) {
            with(|ui| ui.drag_left());
        }

        #[unsafe(method(performDragOperation:))]
        fn perform(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> Bool {
            Bool::new(receive(info))
        }
    }
);

fn receive(info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
    let share = with(|ui| ui.dropping_on_airdrop()).unwrap_or(false);
    let board = info.draggingPasteboard();
    let read = |class| {
        unsafe { board.readObjectsForClasses_options(&NSArray::from_slice(&[class]), None) }
            .map(|found| found.to_vec())
            .unwrap_or_default()
    };
    let files: Vec<_> = read(NSURL::class())
        .into_iter()
        .filter_map(|object: Retained<AnyObject>| object.downcast::<NSURL>().ok())
        .filter(|url| url.isFileURL())
        .collect();
    if !files.is_empty() {
        if share {
            airdrop(&files);
        }
        with(|ui| ui.dropped(if share { &[] } else { &files }));
        return true;
    }
    let promises: Vec<_> = read(NSFilePromiseReceiver::class())
        .into_iter()
        .filter_map(|object| object.downcast::<NSFilePromiseReceiver>().ok())
        .collect();
    with(|ui| ui.dropped(&[]));
    let folder = NSURL::fileURLWithPath(&NSString::from_str(
        &shelf::received_folder().to_string_lossy(),
    ));
    let ready = unsafe {
        NSFileManager::defaultManager()
            .createDirectoryAtURL_withIntermediateDirectories_attributes_error(&folder, true, None)
    };
    if ready.is_err() {
        return false;
    }
    let received = RcBlock::new(move |url: NonNull<NSURL>, error: *mut NSError| {
        if !error.is_null() {
            return;
        }
        let Some(path) = unsafe { url.as_ref() }.path().map(|path| path.to_string()) else {
            return;
        };
        crate::post(move |ui| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path));
            if share {
                airdrop(&[url]);
            } else {
                ui.dropped(&[url]);
            }
        });
    });
    for promise in &promises {
        unsafe {
            promise.receivePromisedFilesAtDestination_options_operationQueue_reader(
                &folder,
                &NSDictionary::new(),
                &NSOperationQueue::new(),
                &received,
            );
        }
    }
    !promises.is_empty()
}

impl Sensor {
    pub fn new(mtm: MainThreadMarker, surface: usize) -> Retained<Sensor> {
        let this = Sensor::alloc(mtm).set_ivars(Press {
            surface: Cell::new(surface),
            ..Press::default()
        });
        let view: Retained<Sensor> = unsafe { msg_send![super(this), init] };
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                CGRect::ZERO,
                NSTrackingAreaOptions::MouseEnteredAndExited
                    | NSTrackingAreaOptions::MouseMoved
                    | NSTrackingAreaOptions::ActiveAlways
                    | NSTrackingAreaOptions::InVisibleRect,
                Some(&view),
                None,
            )
        };
        view.addTrackingArea(&area);
        let mut types = NSFilePromiseReceiver::readableDraggedTypes().to_vec();
        types.push(unsafe { NSPasteboardTypeFileURL }.to_owned());
        view.registerForDraggedTypes(&NSArray::from_retained_slice(&types));
        view
    }

    pub fn set_hits(&self, hits: &[Hit], top: CGPoint) {
        let buttons: Vec<Retained<AnyObject>> = hits
            .iter()
            .map(|hit| {
                let this = Button::alloc().set_ivars(Cell::new(Some(hit.act)));
                let button: Retained<Button> = unsafe { msg_send![super(this), init] };
                button.setAccessibilityRole(Some(unsafe { NSAccessibilityButtonRole }));
                button.setAccessibilityLabel(Some(&NSString::from_str(&hit.label)));
                let origin = CGPoint::new(hit.area.origin.x + top.x, hit.area.origin.y + top.y);
                button.setAccessibilityFrame(CGRect::new(origin, hit.area.size));
                unsafe { button.setAccessibilityParent(Some(self)) };
                button.into()
            })
            .collect();
        unsafe { self.setAccessibilityChildren(Some(&NSArray::from_retained_slice(&buttons))) };
    }
}
