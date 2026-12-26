use std::sync::OnceLock;

use objc2_app_kit::NSWindow;
use objc2_core_foundation::CFArray;
use objc2_foundation::{NSArray, NSNumber};

const ABOVE_LOCK_SCREEN: i32 = 400;

static SPACE: OnceLock<i32> = OnceLock::new();

#[link(name = "SkyLight", kind = "framework")]
unsafe extern "C" {
    fn SLSMainConnectionID() -> i32;
    fn SLSSpaceCreate(connection: i32, one: i32, zero: i32) -> i32;
    fn SLSSpaceSetAbsoluteLevel(connection: i32, space: i32, level: i32) -> i32;
    fn SLSShowSpaces(connection: i32, spaces: &CFArray) -> i32;
    fn SLSSpaceAddWindowsAndRemoveFromSpaces(
        connection: i32,
        space: i32,
        windows: &CFArray,
        mask: i32,
    ) -> i32;
}

pub fn raise(windows: &[&NSWindow]) {
    let numbers: Vec<_> = windows
        .iter()
        .map(|window| NSNumber::new_isize(window.windowNumber()))
        .collect();
    let numbers = NSArray::from_retained_slice(&numbers);
    unsafe {
        let connection = SLSMainConnectionID();
        let space = *SPACE.get_or_init(|| {
            let space = SLSSpaceCreate(connection, 1, 0);
            SLSSpaceSetAbsoluteLevel(connection, space, ABOVE_LOCK_SCREEN);
            let spaces = NSArray::from_retained_slice(&[NSNumber::new_i32(space)]);
            SLSShowSpaces(connection, cast(&spaces));
            space
        });
        SLSSpaceAddWindowsAndRemoveFromSpaces(connection, space, cast(&numbers), 7);
    }
}

fn cast(array: &NSArray<NSNumber>) -> &CFArray {
    unsafe { &*std::ptr::from_ref(array).cast() }
}
