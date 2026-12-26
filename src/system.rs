use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::{c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSRunningApplication;
use objc2_core_audio::{
    AudioObjectAddPropertyListener, AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize,
    AudioObjectHasProperty, AudioObjectID, AudioObjectPropertyAddress, AudioObjectSetPropertyData,
    kAudioDevicePropertyMute, kAudioDevicePropertyTransportType,
    kAudioDeviceTransportTypeBluetooth, kAudioDeviceTransportTypeBluetoothLE,
    kAudioHardwarePropertyDefaultInputDevice, kAudioHardwarePropertyDefaultOutputDevice,
    kAudioHardwarePropertyProcessObjectList, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeInput,
    kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject, kAudioProcessPropertyBundleID,
    kAudioProcessPropertyIsRunningInput, kAudioProcessPropertyIsRunningOutput,
    kAudioProcessPropertyPID,
};
use objc2_core_foundation::{CFDictionary, CFRetained, CFRunLoop, CFString, kCFRunLoopDefaultMode};
use objc2_core_graphics::CGSessionCopyCurrentDictionary;
use objc2_foundation::{
    NSArray, NSBundle, NSDictionary, NSDistributedNotificationCenter, NSNotification,
    NSNotificationCenter, NSNotificationName, NSNumber, NSProcessInfo,
    NSProcessInfoPowerStateDidChangeNotification, NSString,
};
use objc2_io_kit::{
    IOPSCopyPowerSourcesInfo, IOPSCopyPowerSourcesList, IOPSGetPowerSourceDescription,
    IOPSNotificationCreateRunLoopSource,
};
use serde_json::Value;

use crate::after;

const VIRTUAL_MAIN_VOLUME: u32 = u32::from_be_bytes(*b"vmvc");

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Power {
    pub percent: f64,
    pub plugged: bool,
    pub charging: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Focus {
    pub name: String,
    pub symbol: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub pid: i32,
    pub name: String,
}

pub enum Event {
    Power(Power),
    LowPower(bool),
    Focus(Option<Focus>),
    Headphones(String),
    Call(Option<Call>),
    Locked(bool),
    Volume(f64, bool),
    Brightness(f64),
}

type Handler = fn(Event);

thread_local! {
    static HANDLER: Cell<Option<Handler>> = const { Cell::new(None) };
    static WATCHED: RefCell<HashSet<AudioObjectID>> = RefCell::new(HashSet::new());
    static CALL: RefCell<Option<Call>> = const { RefCell::new(None) };
    static OUTPUT: Cell<AudioObjectID> = const { Cell::new(0) };
    static OUTPUTS: RefCell<HashSet<AudioObjectID>> = RefCell::new(HashSet::new());
    static VOLUME: Cell<Option<(f64, bool)>> = const { Cell::new(None) };
    static FOCUS: RefCell<Option<Focus>> = const { RefCell::new(None) };
}

pub fn emit(event: Event) {
    if let Some(handler) = HANDLER.get() {
        handler(event);
    }
}

pub fn start(handler: Handler) {
    HANDLER.set(Some(handler));
    watch_power();
    watch_low_power();
    watch_lock();
    watch_audio();
    watch_focus();
}

fn watch_power() {
    unsafe extern "C-unwind" fn changed(_: *mut c_void) {
        if let Some(power) = power() {
            emit(Event::Power(power));
        }
    }
    unsafe {
        if let Some(source) =
            IOPSNotificationCreateRunLoopSource(Some(changed), std::ptr::null_mut())
            && let Some(main) = CFRunLoop::main()
        {
            main.add_source(Some(&source), kCFRunLoopDefaultMode);
        }
        changed(std::ptr::null_mut());
    }
}

pub fn power() -> Option<Power> {
    let info = IOPSCopyPowerSourcesInfo()?;
    let sources = unsafe { IOPSCopyPowerSourcesList(Some(&info)) }?;
    let sources: &NSArray<AnyObject> = unsafe { &*CFRetained::as_ptr(&sources).as_ptr().cast() };
    let source = sources.firstObject()?;
    let details = unsafe {
        IOPSGetPowerSourceDescription(Some(&info), Some(&*Retained::as_ptr(&source).cast()))
    }?;
    let details: &CFDictionary = &details;
    let details: &NSDictionary<NSString, AnyObject> =
        unsafe { &*std::ptr::from_ref(details).cast() };
    let number = |key: &str| {
        details
            .objectForKey(&NSString::from_str(key))
            .and_then(|value| value.downcast::<NSNumber>().ok())
    };
    let state = details
        .objectForKey(&NSString::from_str("Power Source State"))
        .and_then(|value| value.downcast::<NSString>().ok())?;
    Some(Power {
        percent: number("Current Capacity")?.as_f64() * 100.0
            / number("Max Capacity")?.as_f64().max(1.0),
        plugged: state.to_string() == "AC Power",
        charging: number("Is Charging").is_some_and(|value| value.as_bool()),
    })
}

pub fn low_power() -> bool {
    NSProcessInfo::processInfo().isLowPowerModeEnabled()
}

pub fn observe(center: &NSNotificationCenter, name: &NSNotificationName, work: fn()) {
    let block = RcBlock::new(move |_: NonNull<NSNotification>| {
        DispatchQueue::main().exec_async(work);
    });
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
    };
    std::mem::forget(token);
}

fn watch_low_power() {
    let name = unsafe { NSProcessInfoPowerStateDidChangeNotification };
    observe(&NSNotificationCenter::defaultCenter(), name, || {
        emit(Event::LowPower(low_power()));
    });
}

pub fn locked() -> bool {
    let Some(session) = CGSessionCopyCurrentDictionary() else {
        return false;
    };
    let session: &CFDictionary = &session;
    let session: &NSDictionary<NSString, AnyObject> =
        unsafe { &*std::ptr::from_ref(session).cast() };
    session
        .objectForKey(&NSString::from_str("CGSSessionScreenIsLocked"))
        .and_then(|value| value.downcast::<NSNumber>().ok())
        .is_some_and(|value| value.as_bool())
}

fn watch_lock() {
    let center = NSDistributedNotificationCenter::defaultCenter();
    observe(
        &center,
        &NSString::from_str("com.apple.screenIsLocked"),
        || {
            emit(Event::Locked(true));
        },
    );
    observe(
        &center,
        &NSString::from_str("com.apple.screenIsUnlocked"),
        || {
            emit(Event::Locked(false));
        },
    );
}

fn address(selector: u32, scope: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: kAudioObjectPropertyElementMain,
    }
}

fn read<T: Copy>(object: AudioObjectID, selector: u32, scope: u32, empty: T) -> Option<T> {
    let mut address = address(selector, scope);
    let mut value = empty;
    let mut size = size_of::<T>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (status == 0).then_some(value)
}

fn write<T: Copy>(object: AudioObjectID, selector: u32, scope: u32, mut value: T) {
    let mut address = address(selector, scope);
    unsafe {
        AudioObjectSetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            size_of::<T>() as u32,
            NonNull::from(&mut value).cast(),
        );
    }
}

fn global<T: Copy>(object: AudioObjectID, selector: u32, empty: T) -> Option<T> {
    read(object, selector, kAudioObjectPropertyScopeGlobal, empty)
}

fn read_string(object: AudioObjectID, selector: u32) -> Option<String> {
    let raw = global(object, selector, std::ptr::null_mut::<CFString>())?;
    let string = unsafe { CFRetained::from_raw(NonNull::new(raw)?) };
    Some(string.to_string())
}

fn processes() -> Vec<AudioObjectID> {
    let system = kAudioObjectSystemObject as AudioObjectID;
    let mut address = address(
        kAudioHardwarePropertyProcessObjectList,
        kAudioObjectPropertyScopeGlobal,
    );
    let mut size = 0;
    unsafe {
        if AudioObjectGetPropertyDataSize(
            system,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
        ) != 0
        {
            return Vec::new();
        }
        let mut list = vec![0; size as usize / size_of::<AudioObjectID>()];
        if list.is_empty() {
            return list;
        }
        let status = AudioObjectGetPropertyData(
            system,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::new_unchecked(list.as_mut_ptr()).cast(),
        );
        list.truncate(if status == 0 {
            size as usize / size_of::<AudioObjectID>()
        } else {
            0
        });
        list
    }
}

unsafe extern "C-unwind" fn audio_changed(
    _: AudioObjectID,
    _: u32,
    _: NonNull<AudioObjectPropertyAddress>,
    _: *mut c_void,
) -> i32 {
    DispatchQueue::main().exec_async(refresh_audio);
    after(1.5, refresh_audio);
    0
}

fn listen(object: AudioObjectID, selector: u32, scope: u32) {
    let mut address = address(selector, scope);
    unsafe {
        AudioObjectAddPropertyListener(
            object,
            NonNull::from(&mut address),
            Some(audio_changed),
            std::ptr::null_mut(),
        );
    }
}

fn watch_audio() {
    let system = kAudioObjectSystemObject as AudioObjectID;
    OUTPUT.set(global(system, kAudioHardwarePropertyDefaultOutputDevice, 0).unwrap_or(0));
    listen(
        system,
        kAudioHardwarePropertyDefaultOutputDevice,
        kAudioObjectPropertyScopeGlobal,
    );
    listen(
        system,
        kAudioHardwarePropertyProcessObjectList,
        kAudioObjectPropertyScopeGlobal,
    );
    watch_volume(OUTPUT.get());
    refresh_audio();
}

fn watch_volume(output: AudioObjectID) {
    if OUTPUTS.with_borrow_mut(|known| known.insert(output)) {
        listen(output, VIRTUAL_MAIN_VOLUME, kAudioObjectPropertyScopeOutput);
        listen(
            output,
            kAudioDevicePropertyMute,
            kAudioObjectPropertyScopeOutput,
        );
    }
    VOLUME.set(volume());
}

pub fn volume() -> Option<(f64, bool)> {
    let output = OUTPUT.get();
    let level: f32 = read(
        output,
        VIRTUAL_MAIN_VOLUME,
        kAudioObjectPropertyScopeOutput,
        0.0,
    )?;
    let silent = read(
        output,
        kAudioDevicePropertyMute,
        kAudioObjectPropertyScopeOutput,
        0u32,
    ) == Some(1);
    Some((f64::from(level), silent))
}

pub fn set_volume(level: f64) {
    write(
        OUTPUT.get(),
        VIRTUAL_MAIN_VOLUME,
        kAudioObjectPropertyScopeOutput,
        level as f32,
    );
    set_silent(level == 0.0);
}

pub fn set_silent(silent: bool) {
    write(
        OUTPUT.get(),
        kAudioDevicePropertyMute,
        kAudioObjectPropertyScopeOutput,
        u32::from(silent),
    );
    refresh_audio();
}

fn refresh_audio() {
    let system = kAudioObjectSystemObject as AudioObjectID;
    let output = global(system, kAudioHardwarePropertyDefaultOutputDevice, 0).unwrap_or(0);
    if OUTPUT.replace(output) != output {
        watch_volume(output);
        let transport = global(output, kAudioDevicePropertyTransportType, 0);
        if [
            kAudioDeviceTransportTypeBluetooth,
            kAudioDeviceTransportTypeBluetoothLE,
        ]
        .map(Some)
        .contains(&transport)
            && let Some(name) = read_string(output, kAudioObjectPropertyName)
        {
            emit(Event::Headphones(name));
        }
    }

    let volume = volume();
    if VOLUME.replace(volume) != volume
        && let Some((level, silent)) = volume
    {
        emit(Event::Volume(level, silent));
    }

    let processes = processes();
    WATCHED.with_borrow_mut(|watched| {
        watched.retain(|process| processes.contains(process));
        for &process in &processes {
            if watched.insert(process) {
                listen(
                    process,
                    kAudioProcessPropertyIsRunningInput,
                    kAudioObjectPropertyScopeGlobal,
                );
            }
        }
    });

    let call = find_call(&processes);
    if CALL.with_borrow(|current| *current != call) {
        CALL.replace(call.clone());
        emit(Event::Call(call));
    }
}

fn find_call(processes: &[AudioObjectID]) -> Option<Call> {
    let running = |selector| {
        processes
            .iter()
            .filter(move |&&process| global(process, selector, 0u32) == Some(1))
            .filter_map(|&process| {
                let pid = global(process, kAudioProcessPropertyPID, 0i32)?;
                Some((process, owner(pid)))
            })
    };
    let speaking: HashSet<i32> = running(kAudioProcessPropertyIsRunningOutput)
        .map(|(_, pid)| pid)
        .collect();
    running(kAudioProcessPropertyIsRunningInput).find_map(|(process, owner)| {
        if !speaking.contains(&owner) {
            return None;
        }
        if read_string(process, kAudioProcessPropertyBundleID)
            .is_some_and(|id| id == "com.apple.avconferenced")
        {
            return Some(Call {
                pid: owner,
                name: "FaceTime".into(),
            });
        }
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(owner)?;
        let bundle = app.bundleIdentifier()?.to_string();
        if bundle.starts_with("com.apple.")
            && ![
                "com.apple.FaceTime",
                "com.apple.mobilephone",
                "com.apple.Safari",
            ]
            .contains(&bundle.as_str())
        {
            return None;
        }
        let category = app
            .bundleURL()
            .and_then(|url| NSBundle::bundleWithURL(&url))
            .and_then(|bundle| {
                bundle.objectForInfoDictionaryKey(&NSString::from_str("LSApplicationCategoryType"))
            })
            .and_then(|value| value.downcast::<NSString>().ok())
            .map(|value| value.to_string())
            .unwrap_or_default();
        if category.ends_with(".music") || category.ends_with(".video") {
            return None;
        }
        Some(Call {
            pid: owner,
            name: app.localizedName()?.to_string(),
        })
    })
}

fn owner(pid: i32) -> i32 {
    match unsafe { responsibility_get_pid_responsible_for_pid(pid) } {
        owner if owner > 0 => owner,
        _ => pid,
    }
}

unsafe extern "C" {
    fn responsibility_get_pid_responsible_for_pid(pid: i32) -> i32;
}

fn microphone() -> Option<AudioObjectID> {
    let device = global(
        kAudioObjectSystemObject as AudioObjectID,
        kAudioHardwarePropertyDefaultInputDevice,
        0,
    )?;
    let mut address = address(kAudioDevicePropertyMute, kAudioObjectPropertyScopeInput);
    unsafe { AudioObjectHasProperty(device, NonNull::from(&mut address)) }.then_some(device)
}

pub fn muted() -> Option<bool> {
    read(
        microphone()?,
        kAudioDevicePropertyMute,
        kAudioObjectPropertyScopeInput,
        0u32,
    )
    .map(|value| value == 1)
}

pub fn toggle_mute() {
    if let (Some(device), Some(muted)) = (microphone(), muted()) {
        write(
            device,
            kAudioDevicePropertyMute,
            kAudioObjectPropertyScopeInput,
            u32::from(!muted),
        );
    }
}

fn focus_folder() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/DoNotDisturb/DB")
}

pub fn focus_readable() -> bool {
    std::fs::read_dir(focus_folder()).is_ok()
}

unsafe extern "C" {
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn kqueue() -> c_int;
    fn kevent(
        queue: c_int,
        changes: *const KEvent,
        change_count: c_int,
        events: *mut KEvent,
        event_count: c_int,
        timeout: *const c_void,
    ) -> c_int;
}

#[repr(C)]
#[derive(Clone, Copy)]
struct KEvent {
    ident: usize,
    filter: i16,
    flags: u16,
    fflags: u32,
    data: isize,
    udata: *mut c_void,
}

fn watch_focus() {
    const O_EVTONLY: c_int = 0x8000;
    const EVFILT_VNODE: i16 = -4;
    const EV_ADD_CLEAR: u16 = 0x21;
    const NOTE_WRITE: u32 = 2;
    if !focus_readable() {
        return;
    }
    FOCUS.set(read_focus(&focus_folder()));
    std::thread::spawn(|| {
        let Ok(path) = std::ffi::CString::new(focus_folder().into_os_string().into_encoded_bytes())
        else {
            return;
        };
        unsafe {
            let folder = open(path.as_ptr(), O_EVTONLY);
            let queue = kqueue();
            if folder < 0 || queue < 0 {
                return;
            }
            let mut event = KEvent {
                ident: folder as usize,
                filter: EVFILT_VNODE,
                flags: EV_ADD_CLEAR,
                fflags: NOTE_WRITE,
                data: 0,
                udata: std::ptr::null_mut(),
            };
            kevent(queue, &event, 1, std::ptr::null_mut(), 0, std::ptr::null());
            while kevent(queue, std::ptr::null(), 0, &mut event, 1, std::ptr::null()) > 0 {
                after(0.1, refresh_focus);
            }
        }
    });
}

fn refresh_focus() {
    let focus = read_focus(&focus_folder());
    if FOCUS.with_borrow(|current| *current != focus) {
        FOCUS.set(focus.clone());
        emit(Event::Focus(focus));
    }
}

fn read_focus(folder: &Path) -> Option<Focus> {
    let assertions = std::fs::read(folder.join("Assertions.json")).ok()?;
    let modes = std::fs::read(folder.join("ModeConfigurations.json")).unwrap_or_default();
    parse_focus(&assertions, &modes)
}

fn parse_focus(assertions: &[u8], modes: &[u8]) -> Option<Focus> {
    let assertions: Value = serde_json::from_slice(assertions).ok()?;
    let id = assertions["data"][0]["storeAssertionRecords"][0]["assertionDetails"]
        ["assertionDetailsModeIdentifier"]
        .as_str()?;
    let modes: Value = serde_json::from_slice(modes).unwrap_or_default();
    let detail = |key: &str| {
        modes["data"][0]["modeConfigurations"][id]["mode"][key]
            .as_str()
            .map(String::from)
    };
    Some(Focus {
        name: if id == "com.apple.donotdisturb.mode.default" {
            crate::t("Nie przeszkadzać", "Do Not Disturb").into()
        } else {
            detail("name").unwrap_or_else(|| crate::t("Skupienie", "Focus").into())
        },
        symbol: detail("symbolImageName").unwrap_or_else(|| "moon.fill".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODES: &[u8] = br#"{"data":[{"modeConfigurations":{"com.x.work":{"mode":{"name":"Praca","symbolImageName":"briefcase.fill"}}}}]}"#;

    fn active(id: &str) -> Vec<u8> {
        format!(r#"{{"data":[{{"storeAssertionRecords":[{{"assertionDetails":{{"assertionDetailsModeIdentifier":"{id}"}}}}]}}]}}"#).into_bytes()
    }

    #[test]
    fn reads_the_active_focus() {
        let focus = parse_focus(&active("com.x.work"), MODES).unwrap();
        assert_eq!(
            (focus.name.as_str(), focus.symbol.as_str()),
            ("Praca", "briefcase.fill")
        );
        assert_eq!(
            parse_focus(&active("com.apple.donotdisturb.mode.default"), b"")
                .unwrap()
                .symbol,
            "moon.fill"
        );
    }

    #[test]
    fn no_focus_when_nothing_is_asserted() {
        assert_eq!(parse_focus(br#"{"data":[{}]}"#, MODES), None);
        assert_eq!(
            parse_focus(br#"{"data":[{"storeAssertionRecords":[]}]}"#, MODES),
            None
        );
        assert_eq!(parse_focus(b"broken", MODES), None);
    }

    #[test]
    fn core_audio_lists_processes_with_owners() {
        let processes = processes();
        for &process in &processes {
            if let Some(pid) = global(process, kAudioProcessPropertyPID, 0i32) {
                println!(
                    "{pid} {} {:?}",
                    owner(pid),
                    read_string(process, kAudioProcessPropertyBundleID)
                );
                assert!(owner(pid) == pid || owner(pid) > 0);
            }
        }
        find_call(&processes);
    }

    #[test]
    fn reads_the_real_battery() {
        if let Some(power) = power() {
            assert!((0.0..=100.0).contains(&power.percent));
        }
    }
}
