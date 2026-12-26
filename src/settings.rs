use objc2_foundation::{NSNumber, NSString, NSUserDefaults};

#[derive(Clone, Copy, PartialEq)]
pub enum Key {
    AllScreens,
    Hover,
    Haptics,
    Swipe,
    Lyrics,
    Clips,
    Levels,
    Updates,
}

impl Key {
    fn name(self) -> &'static str {
        match self {
            Key::AllScreens => "allScreens",
            Key::Hover => "hover",
            Key::Haptics => "haptics",
            Key::Swipe => "swipe",
            Key::Lyrics => "lyrics",
            Key::Clips => "clips",
            Key::Levels => "levels",
            Key::Updates => "updates",
        }
    }
}

fn number(name: &str) -> Option<isize> {
    let value = NSUserDefaults::standardUserDefaults().objectForKey(&NSString::from_str(name))?;
    Some(value.downcast::<NSNumber>().ok()?.as_isize())
}

fn store(name: &str, value: isize) {
    NSUserDefaults::standardUserDefaults().setInteger_forKey(value, &NSString::from_str(name));
}

pub fn on(key: Key) -> bool {
    number(key.name()).map_or(key != Key::Clips, |value| value != 0)
}

pub fn toggle(key: Key) {
    store(key.name(), isize::from(!on(key)));
}

pub fn size() -> isize {
    number("size").unwrap_or(0).clamp(0, 2)
}

pub fn scale() -> f64 {
    1.0 + 0.15 * size() as f64
}

pub fn set_size(size: isize) {
    store("size", size);
}

pub fn timer_minutes() -> u32 {
    number("timer").unwrap_or(5).clamp(1, 180) as u32
}

pub fn set_timer_minutes(minutes: u32) {
    store("timer", minutes as isize);
}
