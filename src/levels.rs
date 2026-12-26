use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;

use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::{
    CFBoolean, CFDictionary, CFMachPort, CFRetained, CFRunLoop, CFString, CFType,
    kCFRunLoopCommonModes,
};
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayIsBuiltin, CGEvent, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventTapProxy, CGEventType, CGGetOnlineDisplayList,
};

use crate::settings::{self, Key};
use crate::system::{self, Event};

const SYSTEM_DEFINED: u32 = 14;
const MEDIA_KEYS: i16 = 8;
const STEP: f64 = 1.0 / 16.0;

#[link(name = "DisplayServices", kind = "framework")]
unsafe extern "C" {
    fn DisplayServicesGetBrightness(display: CGDirectDisplayID, brightness: *mut f32) -> i32;
    fn DisplayServicesSetBrightness(display: CGDirectDisplayID, brightness: f32) -> i32;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: &CFDictionary) -> u8;
}

thread_local! {
    static TAP: RefCell<Option<CFRetained<CFMachPort>>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    Volume(f64),
    Mute,
    Brightness(f64),
}

pub fn allowed() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

pub fn ask() {
    let prompt = CFString::from_static_str("AXTrustedCheckOptionPrompt");
    let yes: &CFType = CFBoolean::new(true).as_ref();
    let options = CFDictionary::from_slices(&[&*prompt], &[yes]);
    unsafe { AXIsProcessTrustedWithOptions(options.as_opaque()) };
}

pub fn watch() {
    if TAP.with_borrow(Option::is_some) || !allowed() {
        return;
    }
    unsafe {
        let Some(tap) = CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            1 << SYSTEM_DEFINED,
            Some(tapped),
            std::ptr::null_mut(),
        ) else {
            return;
        };
        if let (Some(source), Some(main)) = (
            CFMachPort::new_run_loop_source(None, Some(&tap), 0),
            CFRunLoop::main(),
        ) {
            main.add_source(Some(&source), kCFRunLoopCommonModes);
            TAP.set(Some(tap));
        }
    }
}

unsafe extern "C-unwind" fn tapped(
    _: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    _: *mut c_void,
) -> *mut CGEvent {
    let pass = event.as_ptr();
    if kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput {
        TAP.with_borrow(|tap| {
            if let Some(tap) = tap {
                CGEvent::tap_enable(tap, true);
            }
        });
        return pass;
    }
    let handled = kind.0 == SYSTEM_DEFINED
        && settings::on(Key::Levels)
        && autoreleasepool(|_| handle(unsafe { event.as_ref() })).is_some();
    if handled { std::ptr::null_mut() } else { pass }
}

fn handle(event: &CGEvent) -> Option<()> {
    let event = NSEvent::eventWithCGEvent(event)?;
    if event.r#type() != NSEventType::SystemDefined || event.subtype().0 != MEDIA_KEYS {
        return None;
    }
    let flags = event.modifierFlags();
    let fine = flags.contains(NSEventModifierFlags::Option | NSEventModifierFlags::Shift);
    if flags.contains(NSEventModifierFlags::Option) && !fine {
        return None;
    }
    let (press, down) = decode(event.data1(), fine)?;
    if down { apply(press) } else { Some(()) }
}

fn decode(data: isize, fine: bool) -> Option<(Press, bool)> {
    let step = if fine { STEP / 4.0 } else { STEP };
    let press = match (data >> 16) & 0xffff {
        0 => Press::Volume(step),
        1 => Press::Volume(-step),
        2 => Press::Brightness(step),
        3 => Press::Brightness(-step),
        7 => Press::Mute,
        _ => return None,
    };
    Some((press, (data >> 8) & 0xff == 0x0a))
}

fn apply(press: Press) -> Option<()> {
    match press {
        Press::Volume(step) => {
            let (volume, _) = system::volume()?;
            system::set_volume((volume + step).clamp(0.0, 1.0));
        }
        Press::Mute => {
            let (_, muted) = system::volume()?;
            system::set_silent(!muted);
        }
        Press::Brightness(step) => {
            let display = builtin()?;
            let mut value = 0.0;
            if unsafe { DisplayServicesGetBrightness(display, &mut value) } != 0 {
                return None;
            }
            let value = (f64::from(value) + step).clamp(0.0, 1.0);
            unsafe { DisplayServicesSetBrightness(display, value as f32) };
            system::emit(Event::Brightness(value));
        }
    }
    Some(())
}

fn builtin() -> Option<CGDirectDisplayID> {
    let mut displays = [0; 16];
    let mut count = 0;
    unsafe { CGGetOnlineDisplayList(16, displays.as_mut_ptr(), &mut count) };
    displays[..count as usize]
        .iter()
        .copied()
        .find(|&display| CGDisplayIsBuiltin(display))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_keys_are_decoded() {
        assert_eq!(
            decode(0x0000_0a00, false),
            Some((Press::Volume(STEP), true))
        );
        assert_eq!(
            decode(0x0003_0b00, true),
            Some((Press::Brightness(-STEP / 4.0), false))
        );
        assert_eq!(decode(0x0007_0a00, false), Some((Press::Mute, true)));
        assert_eq!(decode(0x0010_0a00, false), None);
    }
}
