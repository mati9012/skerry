use std::cell::{Cell, RefCell};
use std::ffi::{c_int, c_void};
use std::io::{BufRead, Write};
use std::ptr::NonNull;
use std::time::Duration;

use block2::{DynBlock, RcBlock};
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::msg_send;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFData, CFDictionary, CFRunLoop};
use objc2_foundation::{
    NSArray, NSData, NSDataBase64EncodingOptions, NSDictionary, NSJSONSerialization,
    NSJSONWritingOptions, NSMutableDictionary, NSNotification, NSNotificationCenter, NSNumber,
    NSString, ns_string,
};
use objc2_image_io::{
    CGImageDestination, CGImageSource, kCGImageSourceCreateThumbnailFromImageAlways,
    kCGImageSourceThumbnailMaxPixelSize,
};

const ARTWORK_PIXELS: i32 = 256;

type InfoBlock = DynBlock<dyn Fn(*const NSDictionary<NSString, AnyObject>)>;
type CommandsBlock = DynBlock<dyn Fn(*const NSArray<AnyObject>)>;
type ClientBlock = DynBlock<dyn Fn(*const AnyObject)>;

#[link(name = "MediaRemote", kind = "framework")]
unsafe extern "C" {
    fn MRMediaRemoteRegisterForNowPlayingNotifications(queue: &DispatchQueue);
    fn MRMediaRemoteGetNowPlayingInfo(queue: &DispatchQueue, block: &InfoBlock);
    fn MRMediaRemoteGetNowPlayingClient(queue: &DispatchQueue, block: &ClientBlock);
    fn MRMediaRemoteGetSupportedCommands(queue: &DispatchQueue, block: &CommandsBlock);
    fn MRMediaRemoteCommandInfoGetCommand(info: *const AnyObject) -> c_int;
    fn MRMediaRemoteCommandInfoGetEnabled(info: *const AnyObject) -> bool;
    fn MRMediaRemoteSetShuffleMode(mode: c_int);
    fn MRMediaRemoteSetRepeatMode(mode: c_int);
    fn MRMediaRemoteSendCommand(command: c_int, options: *const c_void) -> bool;
    fn MRMediaRemoteSetElapsedTime(seconds: f64);
}

thread_local! {
    static PENDING: Cell<bool> = const { Cell::new(false) };
    static APP: RefCell<Option<Retained<NSString>>> = const { RefCell::new(None) };
    static MODES: RefCell<Vec<(&'static str, Retained<NSNumber>)>> = const { RefCell::new(Vec::new()) };
    static ARTWORK_KEY: RefCell<String> = const { RefCell::new(String::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn skerry_run() {
    let center = NSNotificationCenter::defaultCenter();
    let refresh = RcBlock::new(|_: NonNull<NSNotification>| {
        DispatchQueue::main().exec_async(schedule);
    });
    for name in [
        "kMRMediaRemoteNowPlayingInfoDidChangeNotification",
        "kMRMediaRemoteNowPlayingApplicationDidChangeNotification",
        "kMRMediaRemoteNowPlayingApplicationIsPlayingDidChangeNotification",
        "kMRMediaRemoteSupportedCommandsDidChangeNotification",
    ] {
        let observer = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(&NSString::from_str(name)),
                None,
                None,
                &refresh,
            )
        };
        std::mem::forget(observer);
    }
    unsafe { MRMediaRemoteRegisterForNowPlayingNotifications(DispatchQueue::main()) };
    std::thread::spawn(read_commands);
    schedule();
    CFRunLoop::run();
}

fn read_commands() {
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        DispatchQueue::main().exec_async(move || unsafe {
            match line.split_once(' ') {
                Some(("send", id)) => {
                    if let Ok(id) = id.parse() {
                        MRMediaRemoteSendCommand(id, std::ptr::null());
                    }
                }
                Some(("shuffle", mode)) => {
                    if let Ok(mode) = mode.parse() {
                        MRMediaRemoteSetShuffleMode(mode);
                    }
                }
                Some(("repeat", mode)) => {
                    if let Ok(mode) = mode.parse() {
                        MRMediaRemoteSetRepeatMode(mode);
                    }
                }
                Some(("seek", seconds)) => {
                    if let Ok(seconds) = seconds.parse() {
                        MRMediaRemoteSetElapsedTime(seconds);
                    }
                }
                _ => {}
            }
            schedule();
        });
    }
    std::process::exit(0);
}

fn schedule() {
    if PENDING.replace(true) {
        return;
    }
    let when = DispatchTime::try_from(Duration::from_millis(60)).unwrap();
    let _ = DispatchQueue::main().after(when, || {
        PENDING.set(false);
        fetch();
    });
}

fn fetch() {
    let info = RcBlock::new(|info: *const NSDictionary<NSString, AnyObject>| {
        autoreleasepool(|_| emit(unsafe { info.as_ref() }));
    });
    let commands = RcBlock::new(move |commands: *const NSArray<AnyObject>| {
        let commands = unsafe { commands.as_ref() }
            .map(|commands| commands.to_vec())
            .unwrap_or_default();
        let modes = commands.iter().filter_map(|command| unsafe {
            let info = Retained::as_ptr(command);
            let (name, key) = match MRMediaRemoteCommandInfoGetCommand(info) {
                21 => ("liked", "IsActiveKey"),
                25 => ("repeat", "RepeatMode"),
                26 => ("shuffle", "ShuffleMode"),
                _ => return None,
            };
            if !MRMediaRemoteCommandInfoGetEnabled(info) {
                return None;
            }
            let options: Option<Retained<NSDictionary<NSString, AnyObject>>> =
                msg_send![command, options];
            let key = NSString::from_str(&format!("kMRMediaRemoteCommandInfo{key}"));
            let mode =
                options.and_then(|options| options.objectForKey(&key)?.downcast::<NSNumber>().ok());
            Some((
                name,
                NSNumber::new_i32(mode.map_or(0, |mode| mode.as_i32())),
            ))
        });
        MODES.replace(modes.collect());
        unsafe { MRMediaRemoteGetNowPlayingInfo(DispatchQueue::main(), &info) };
    });
    let client = RcBlock::new(move |client: *const AnyObject| {
        let app = unsafe { client.as_ref() }.and_then(|client| unsafe {
            let parent: Option<Retained<NSString>> =
                msg_send![client, parentApplicationBundleIdentifier];
            parent.or_else(|| msg_send![client, bundleIdentifier])
        });
        APP.replace(app);
        unsafe { MRMediaRemoteGetSupportedCommands(DispatchQueue::main(), &commands) };
    });
    unsafe { MRMediaRemoteGetNowPlayingClient(DispatchQueue::main(), &client) };
}

fn emit(info: Option<&NSDictionary<NSString, AnyObject>>) {
    let out = NSMutableDictionary::<NSString, AnyObject>::new();
    if let Some(info) = info {
        let get = |key: &str| {
            info.objectForKey(&NSString::from_str(&format!(
                "kMRMediaRemoteNowPlayingInfo{key}"
            )))
        };
        let text = |key: &str| {
            get(key)
                .and_then(|value| value.downcast::<NSString>().ok())
                .map(|value| value.to_string())
                .unwrap_or_default()
        };
        for (name, key) in [("title", "Title"), ("artist", "Artist"), ("album", "Album")] {
            out.insert(&*NSString::from_str(name), &NSString::from_str(&text(key)));
        }
        for (name, key) in [
            ("duration", "Duration"),
            ("elapsed", "ElapsedTime"),
            ("rate", "PlaybackRate"),
        ] {
            let value = get(key)
                .and_then(|value| value.downcast::<NSNumber>().ok())
                .map_or(0.0, |value| value.as_f64());
            if value.is_finite() {
                out.insert(&*NSString::from_str(name), &NSNumber::new_f64(value));
            }
        }
        if let Some(date) = get("Timestamp") {
            let seconds: f64 = unsafe { msg_send![&*date, timeIntervalSince1970] };
            out.insert(ns_string!("timestamp"), &NSNumber::new_f64(seconds));
        }
        for (name, mode) in MODES.take() {
            out.insert(&*NSString::from_str(name), &mode);
        }
        APP.with_borrow(|app| {
            if let Some(app) = app {
                out.insert(ns_string!("app"), app);
            }
        });

        let track = format!("{}\n{}\n{}", text("Title"), text("Artist"), text("Album"));
        let artwork = get("ArtworkData").and_then(|value| value.downcast::<NSData>().ok());
        let key = format!("{track}\n{}", artwork.as_ref().map_or(0, |data| data.len()));
        if ARTWORK_KEY.with_borrow(|last| *last != key) {
            let encoded = artwork
                .and_then(|data| thumbnail(&data))
                .map(|data| data.base64EncodedStringWithOptions(NSDataBase64EncodingOptions(0)))
                .unwrap_or_default();
            out.insert(ns_string!("artwork"), &encoded);
            ARTWORK_KEY.replace(key);
        }
    } else {
        ARTWORK_KEY.replace(String::new());
    }

    let json = unsafe {
        NSJSONSerialization::dataWithJSONObject_options_error(&out, NSJSONWritingOptions(0))
    };
    if let Ok(json) = json {
        let mut line = json.to_vec();
        line.push(b'\n');
        let mut stdout = std::io::stdout().lock();
        if stdout
            .write_all(&line)
            .and_then(|()| stdout.flush())
            .is_err()
        {
            std::process::exit(0);
        }
    }
}

fn thumbnail(data: &NSData) -> Option<Retained<NSData>> {
    let data = CFData::from_bytes(&data.to_vec());
    let output = objc2_core_foundation::CFMutableData::new(None, 0)?;
    unsafe {
        let source = CGImageSource::with_data(&data, None)?;
        let yes = objc2_core_foundation::CFBoolean::new(true);
        let size = objc2_core_foundation::CFNumber::new_i32(ARTWORK_PIXELS);
        let options = CFDictionary::from_slices(
            &[
                kCGImageSourceCreateThumbnailFromImageAlways,
                kCGImageSourceThumbnailMaxPixelSize,
            ],
            &[
                yes.as_ref() as &objc2_core_foundation::CFType,
                size.as_ref(),
            ],
        );
        let image = source.thumbnail_at_index(0, Some(options.as_opaque()))?;
        let kind = objc2_core_foundation::CFString::from_static_str("public.jpeg");
        let destination = CGImageDestination::with_data(&output, &kind, 1, None)?;
        destination.add_image(&image, None);
        destination
            .finalize()
            .then(|| NSData::with_bytes(&output.to_vec()))
    }
}
