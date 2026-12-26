use std::cell::RefCell;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_app_kit::NSColorSpace;
use objc2_event_kit::{
    EKAuthorizationStatus, EKEntityType, EKEventStore, EKEventStoreChangedNotification,
};
use objc2_foundation::{
    NSDate, NSDateFormatter, NSDateFormatterStyle, NSError, NSNotificationCenter,
};

use crate::layers::{BLUE, Rgb};
use crate::{post, system};

const AHEAD: f64 = 36.0 * 3600.0;
const MEETINGS: [&str; 6] = [
    "meet.google.com",
    "zoom.us",
    "teams.microsoft.com",
    "teams.live.com",
    "webex.com",
    "whereby.com",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Access {
    Unasked,
    Denied,
    Granted,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Meeting {
    pub title: String,
    pub start: f64,
    pub end: f64,
    pub tint: Rgb,
    pub link: Option<String>,
}

thread_local! {
    static STORE: RefCell<Option<Retained<EKEventStore>>> = const { RefCell::new(None) };
}

fn store() -> Retained<EKEventStore> {
    STORE.with_borrow_mut(|store| {
        store
            .get_or_insert_with(|| unsafe { EKEventStore::new() })
            .clone()
    })
}

pub fn access() -> Access {
    match unsafe { EKEventStore::authorizationStatusForEntityType(EKEntityType::Event) } {
        EKAuthorizationStatus::FullAccess => Access::Granted,
        EKAuthorizationStatus::NotDetermined => Access::Unasked,
        _ => Access::Denied,
    }
}

pub fn ask() {
    let done = RcBlock::new(|_: Bool, _: *mut NSError| {
        post(|ui| {
            watch();
            ui.meetings_changed();
        });
    });
    unsafe { store().requestFullAccessToEventsWithCompletion(RcBlock::as_ptr(&done)) };
}

pub fn watch() {
    if access() == Access::Granted {
        let changed = || post(|ui| ui.meetings_changed());
        system::observe(
            &NSNotificationCenter::defaultCenter(),
            unsafe { EKEventStoreChangedNotification },
            changed,
        );
    }
}

pub fn upcoming() -> Vec<Meeting> {
    if access() != Access::Granted {
        return Vec::new();
    }
    let store = store();
    let now = NSDate::now();
    let until = NSDate::dateWithTimeIntervalSinceNow(AHEAD);
    let mut meetings: Vec<_> = unsafe {
        let events = store.predicateForEventsWithStartDate_endDate_calendars(&now, &until, None);
        store.eventsMatchingPredicate(&events)
    }
    .iter()
    .filter(|event| !unsafe { event.isAllDay() })
    .map(|event| unsafe {
        let places = [
            event.URL().and_then(|url| url.absoluteString()),
            event.location(),
            event.notes(),
        ];
        let tint = event
            .calendar()
            .and_then(|calendar| {
                calendar
                    .color()
                    .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
            })
            .map_or(BLUE, |color| {
                (
                    color.redComponent(),
                    color.greenComponent(),
                    color.blueComponent(),
                )
            });
        Meeting {
            title: event.title().to_string(),
            start: event.startDate().timeIntervalSince1970(),
            end: event.endDate().timeIntervalSince1970(),
            tint,
            link: places
                .into_iter()
                .flatten()
                .find_map(|place| link(&place.to_string())),
        }
    })
    .collect();
    meetings.sort_by(|a, b| a.start.total_cmp(&b.start));
    meetings
}

pub fn hour(time: f64) -> String {
    let format = NSDateFormatter::new();
    format.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    format
        .stringFromDate(&NSDate::dateWithTimeIntervalSince1970(time))
        .to_string()
}

fn link(text: &str) -> Option<String> {
    text.split(|letter: char| letter.is_whitespace() || "<>\"'()".contains(letter))
        .filter(|word| word.starts_with("https://"))
        .find(|word| {
            let host = word["https://".len()..]
                .split(['/', '\\', '?', '#', ':', '@'])
                .next()
                .unwrap_or_default();
            let trusted = |name: &&str| host == *name || host.ends_with(&format!(".{name}"));
            MEETINGS.iter().any(trusted) && !word.contains('@')
        })
        .map(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_only_real_meeting_links() {
        let zoom = "https://us02web.zoom.us/j/123?pwd=a";
        assert_eq!(link(&format!("Dołącz: <{zoom}>")).as_deref(), Some(zoom));
        assert_eq!(link("https://example.com/zoom.us"), None);
        assert_eq!(link("https://evilzoom.us/j/1"), None);
        assert_eq!(link("https://zoom.us@evil.com/j/1"), None);
        assert_eq!(link("http://zoom.us/j/1"), None);
        assert_eq!(link(r"https://evil.com\.zoom.us/j/1"), None);
    }
}
