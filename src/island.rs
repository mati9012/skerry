use std::time::{SystemTime, UNIX_EPOCH};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker, Message};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSHapticFeedbackManager, NSHapticFeedbackPattern,
    NSHapticFeedbackPerformanceTime, NSHapticFeedbackPerformer, NSImage, NSRunningApplication,
    NSSharingService, NSSharingServiceNameSendViaAirDrop, NSSound, NSWorkspace,
    NSWorkspaceOpenConfiguration,
};
use objc2_core_foundation::CGSize;
use objc2_foundation::{NSArray, NSError, NSString, NSURL, ns_string};
use objc2_quick_look_thumbnailing::{
    QLThumbnailGenerationRequest, QLThumbnailGenerationRequestRepresentationTypes,
    QLThumbnailGenerator, QLThumbnailRepresentation,
};

use crate::calendar::{self, Access, Meeting};
use crate::layers::{self, BLUE, GRAY, GREEN, ORANGE, PURPLE, RED, Rgb, WHITE, YELLOW};
use crate::lyrics::{self, Lines};
use crate::media::{self, Media, Player};
use crate::scenes::{Act, Hit, Painter, ROW, SHELF_WIDTH, TILE, clock};
use crate::settings::{self, Key};
use crate::shelf::Shelf;
use crate::surface::{self, Surface, contains};
use crate::system::{self, Call, Event, Focus, Power};
use crate::update::Update;
use crate::{after, claude, clips, net, post, t, with};

const NOTICE_SECONDS: f64 = 2.8;
const LEVEL_SECONDS: f64 = 1.4;
const ALARM_SECONDS: f64 = 12.0;
const PAUSED_SECONDS: f64 = 8.0;
const REMIND_BEFORE: f64 = 300.0;
const MISCLICK_SECONDS: f64 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab {
    Music,
    Call,
    Shelf,
    Timer,
    Calendar,
    Clips,
    Claude,
}

pub enum Value {
    None,
    Text(String, Rgb),
    Battery(f64, Rgb),
    Level(f64),
}

pub struct Notice {
    pub symbol: String,
    pub tint: Rgb,
    pub title: String,
    pub value: Value,
    pub act: Option<Act>,
}

impl Notice {
    fn new(symbol: &str, tint: Rgb, title: &str, value: Value) -> Notice {
        Notice {
            symbol: symbol.into(),
            tint,
            title: title.into(),
            value,
            act: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timer {
    pub total: f64,
    pub end: f64,
    pub paused: Option<f64>,
}

impl Timer {
    pub fn left(&self) -> f64 {
        self.paused.unwrap_or_else(|| (self.end - now()).max(0.0))
    }

    fn toggle(&mut self) {
        match self.paused.take() {
            Some(left) => self.end = now() + left,
            None => self.paused = Some((self.end - now()).max(0.0)),
        }
    }
}

pub struct Island {
    surfaces: Vec<Surface>,
    active: usize,
    player: Option<Player>,
    pub media: Option<Media>,
    show_paused: bool,
    lyrics: Option<((String, String), Lines)>,
    pub call: Option<(Call, f64)>,
    pub power: Power,
    focus: Option<Focus>,
    pub notice: Option<Notice>,
    pub notice_id: u32,
    pub timer: Option<Timer>,
    pub meetings: Vec<Meeting>,
    pub clips: Vec<String>,
    pub requests: Vec<claude::Request>,
    asked_at: f64,
    pub update: Option<Update>,
    open: Option<Tab>,
    hovering: bool,
    pub dragging: bool,
    dragging_out: bool,
    pub locked: bool,
    pub shelf: Shelf,
    pub scroll: f64,
    swipe: Option<f64>,
    hover_round: u32,
    pause_round: u32,
    notice_round: u32,
    clock_round: u32,
    timer_round: u32,
    remind_round: u32,
}

pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

impl Island {
    pub fn new(mtm: MainThreadMarker) -> Island {
        let mut island = Island {
            surfaces: Vec::new(),
            active: 0,
            player: None,
            media: None,
            show_paused: false,
            lyrics: None,
            call: None,
            power: system::power().unwrap_or_default(),
            focus: None,
            notice: None,
            notice_id: 0,
            timer: None,
            meetings: calendar::upcoming(),
            clips: Vec::new(),
            requests: Vec::new(),
            asked_at: 0.0,
            update: None,
            open: None,
            hovering: false,
            dragging: false,
            dragging_out: false,
            locked: system::locked(),
            shelf: Shelf::load(),
            scroll: 0.0,
            swipe: None,
            hover_round: 0,
            pause_round: 0,
            notice_round: 0,
            clock_round: 0,
            timer_round: 0,
            remind_round: 0,
        };
        island.arrange(mtm);
        island.remind();
        island
    }

    pub fn arrange(&mut self, mtm: MainThreadMarker) {
        let places = surface::places(mtm, settings::on(Key::AllScreens));
        if places
            .iter()
            .ne(self.surfaces.iter().map(|surface| &surface.place))
        {
            self.surfaces = places
                .into_iter()
                .enumerate()
                .map(|(index, place)| Surface::new(mtm, index, place))
                .collect();
            self.active = 0;
            self.open = None;
            self.hovering = false;
        }
        self.refresh();
    }

    pub fn start_player(&mut self) {
        self.player = Player::start(
            |line| {
                post(move |ui| {
                    let media = Media::parse(&line, ui.media.as_ref());
                    ui.media_changed(media);
                });
            },
            || post(Island::start_player),
        );
    }

    fn media_changed(&mut self, media: Option<Media>) {
        let was_playing = self.media.as_ref().is_some_and(|media| media.playing);
        let playing = media.as_ref().is_some_and(|media| media.playing);
        self.media = media;
        if playing {
            self.show_paused = true;
            self.pause_round += 1;
        } else if was_playing {
            self.pause_round += 1;
            let round = self.pause_round;
            after(PAUSED_SECONDS, move || {
                with(|ui| {
                    if ui.pause_round == round {
                        ui.show_paused = false;
                        ui.refresh();
                    }
                });
            });
        }
        self.want_lyrics();
        self.refresh();
    }

    fn want_lyrics(&mut self) {
        let Some(media) = &self.media else {
            return;
        };
        let song = media.song();
        let known = self
            .lyrics
            .as_ref()
            .is_some_and(|(known, _)| *known == song);
        if self.open == Some(Tab::Music)
            && settings::on(Key::Lyrics)
            && !known
            && !media.artist.is_empty()
            && (1.0..lyrics::LONGEST_SONG).contains(&media.duration)
        {
            lyrics::fetch(&media.title, &media.artist, media.duration);
            self.lyrics = Some((song, Lines::new()));
        }
    }

    pub fn lyrics_found(&mut self, song: (String, String), lines: Lines) {
        if self
            .lyrics
            .as_ref()
            .is_some_and(|(known, _)| *known == song)
        {
            self.lyrics = Some((song, lines));
            self.refresh();
        }
    }

    pub fn lines(&self) -> Option<&Lines> {
        let (song, lines) = self.lyrics.as_ref()?;
        let current = *song == self.media.as_ref()?.song();
        (current && !lines.is_empty() && settings::on(Key::Lyrics)).then_some(lines)
    }

    pub fn event(&mut self, event: Event) {
        match event {
            Event::Power(power) => {
                let old = std::mem::replace(&mut self.power, power);
                if power.plugged != old.plugged {
                    self.notify(self.power_notice());
                } else if !power.plugged
                    && [20.0, 10.0, 5.0]
                        .iter()
                        .any(|&limit| old.percent > limit && power.percent <= limit)
                {
                    let title = t("Słaba bateria", "Low Battery");
                    self.notify(Notice::new(
                        "battery.25percent",
                        RED,
                        title,
                        Value::Battery(power.percent, RED),
                    ));
                } else if power != old && self.open.is_some() {
                    self.refresh();
                }
            }
            Event::LowPower(on) => {
                let tint = if on { YELLOW } else { GRAY };
                let title = t("Niskie zużycie", "Low Power");
                self.notify(Notice::new(
                    "battery.50percent",
                    tint,
                    title,
                    state(on, tint),
                ));
            }
            Event::Focus(focus) => {
                let on = focus.is_some();
                let old = std::mem::replace(&mut self.focus, focus.clone());
                if let Some(focus) = focus.or(old) {
                    let tint = if on { PURPLE } else { GRAY };
                    self.notify(Notice::new(
                        &focus.symbol,
                        tint,
                        &focus.name,
                        state(on, tint),
                    ));
                }
            }
            Event::Headphones(name) => {
                let symbol = if name.contains("AirPods") {
                    "airpods"
                } else {
                    "headphones"
                };
                let value = Value::Text(t("Połączono", "Connected").into(), GREEN);
                self.notify(Notice::new(symbol, WHITE, &name, value));
            }
            Event::Call(call) => {
                self.call = call.map(|call| (call, now()));
                if self.open == Some(Tab::Call) && self.call.is_none() {
                    self.open = Some(Tab::Music);
                }
                self.refresh();
            }
            Event::Locked(locked) => {
                self.locked = locked;
                self.open = None;
                self.hovering = false;
                if locked {
                    self.requests
                        .drain(..)
                        .for_each(|request| request.answer(None));
                }
                let symbol = if locked {
                    "lock.fill"
                } else {
                    "lock.open.fill"
                };
                self.notify(Notice::new(symbol, WHITE, "", Value::None));
            }
            Event::Volume(level, silent) => {
                if settings::on(Key::Levels) {
                    let symbol = match level {
                        _ if silent => "speaker.slash.fill",
                        level if level < 0.34 => "speaker.wave.1.fill",
                        level if level < 0.67 => "speaker.wave.2.fill",
                        _ => "speaker.wave.3.fill",
                    };
                    let level = if silent { 0.0 } else { level };
                    self.notify(Notice::new(
                        symbol,
                        WHITE,
                        t("Głośność", "Volume"),
                        Value::Level(level),
                    ));
                }
            }
            Event::Brightness(level) => {
                self.notify(Notice::new(
                    "sun.max.fill",
                    WHITE,
                    t("Jasność", "Brightness"),
                    Value::Level(level),
                ));
            }
        }
    }

    fn power_notice(&self) -> Notice {
        let Power {
            percent,
            plugged,
            charging,
        } = self.power;
        if plugged {
            let title = if charging {
                t("Ładowanie", "Charging")
            } else {
                t("Podłączono", "Plugged In")
            };
            Notice::new("bolt.fill", GREEN, title, Value::Battery(percent, GREEN))
        } else {
            let tint = if percent <= 20.0 { RED } else { WHITE };
            Notice::new(
                "powerplug.fill",
                GRAY,
                t("Odłączono", "Unplugged"),
                Value::Battery(percent, tint),
            )
        }
    }

    fn notify(&mut self, notice: Notice) {
        let sliding = matches!(notice.value, Value::Level(_));
        let same = sliding
            && self
                .notice
                .as_ref()
                .is_some_and(|shown| shown.title == notice.title);
        let seconds = match notice.act {
            Some(Act::TimerStop) => ALARM_SECONDS,
            _ if sliding => LEVEL_SECONDS,
            _ => NOTICE_SECONDS,
        };
        self.notice = Some(notice);
        if !same {
            self.notice_id += 1;
        }
        self.notice_round += 1;
        let round = self.notice_round;
        self.refresh();
        after(seconds, move || {
            with(|ui| {
                if ui.notice_round == round {
                    ui.notice = None;
                    ui.refresh();
                }
            });
        });
    }

    pub fn update_found(&mut self, update: Option<Update>, asked: bool, reached: bool) {
        let fresh = update.is_some() && update != self.update;
        if reached {
            self.update = update;
        }
        if let Some(update) = self.update.as_ref().filter(|_| fresh || asked) {
            let title = format!("Skerry {}", update.version);
            let value = Value::Text(t("Pobierz", "Download").into(), BLUE);
            let notice = Notice::new("arrow.down.to.line", BLUE, &title, value);
            self.notify(Notice {
                act: Some(Act::Download),
                ..notice
            });
        } else if asked {
            let (symbol, title) = if reached {
                (
                    "checkmark",
                    t("Masz najnowszą wersję", "Skerry is up to date"),
                )
            } else {
                (
                    "wifi.slash",
                    t("Nie udało się sprawdzić", "Could not check"),
                )
            };
            self.notify(Notice::new(symbol, WHITE, title, Value::None));
        }
    }

    pub fn forget_copies(&mut self) {
        self.clips.clear();
        self.open = None;
    }

    pub fn copied(&mut self, text: String) {
        clips::remember(&mut self.clips, text);
        if self.open == Some(Tab::Clips) {
            self.refresh();
        }
    }

    pub fn meetings_changed(&mut self) {
        self.meetings = calendar::upcoming();
        self.remind();
        self.refresh();
    }

    fn remind(&mut self) {
        self.remind_round += 1;
        let round = self.remind_round;
        let next = self
            .meetings
            .iter()
            .map(|meeting| meeting.start)
            .find(|start| start - REMIND_BEFORE > now());
        let Some(start) = next else {
            return;
        };
        after(start - REMIND_BEFORE - now(), move || {
            with(|ui| {
                if ui.remind_round != round {
                    return;
                }
                ui.meetings_changed();
                let due = ui
                    .meetings
                    .iter()
                    .find(|meeting| meeting.start == start && start > now());
                if let Some(meeting) = due {
                    let title = if ui.locked {
                        t("Spotkanie", "Meeting")
                    } else {
                        &meeting.title
                    };
                    let minutes = ((start - now()) / 60.0).ceil();
                    let value = Value::Text(format!("{} {minutes} min", t("za", "in")), ORANGE);
                    let notice = Notice::new("calendar", ORANGE, title, value);
                    ui.notify(Notice {
                        act: Some(Act::Open(Tab::Calendar)),
                        ..notice
                    });
                }
            });
        });
    }

    pub fn claude_asks(&mut self, request: claude::Request) {
        if self.locked {
            return request.answer(None);
        }
        self.requests.push(request);
        if self.requests.len() == 1 {
            self.asked_at = now();
            self.open = Some(Tab::Claude);
        }
        self.refresh();
    }

    pub fn claude_gone(&mut self, id: u64) {
        let first = self.requests.first().map(|request| request.id);
        self.requests.retain(|request| request.id != id);
        if first == Some(id) {
            self.next_request();
        } else {
            self.refresh();
        }
    }

    fn next_request(&mut self) {
        self.asked_at = now();
        if self.requests.is_empty() && self.open == Some(Tab::Claude) {
            self.open = None;
        }
        self.refresh();
    }

    fn run_timer(&mut self) {
        self.timer_round += 1;
        self.tick_timer(self.timer_round);
        self.refresh();
    }

    fn tick_timer(&mut self, round: u32) {
        let Some(timer) = self.timer.filter(|timer| timer.paused.is_none()) else {
            return;
        };
        if timer.left() <= 0.0 {
            self.timer = None;
            if self.open == Some(Tab::Timer) {
                self.open = None;
            }
            if let Some(sound) = NSSound::soundNamed(ns_string!("Glass")) {
                sound.play();
            }
            let value = Value::Text(clock(timer.total), ORANGE);
            let notice = Notice::new("timer", ORANGE, t("Koniec czasu", "Time's Up"), value);
            return self.notify(Notice {
                act: Some(Act::TimerStop),
                ..notice
            });
        }
        after(timer.left().min(1.0), move || {
            with(|ui| {
                if ui.timer_round == round {
                    ui.tick_timer(round);
                }
            });
        });
    }

    pub fn activities(&self) -> Vec<Tab> {
        let music = self
            .media
            .as_ref()
            .is_some_and(|media| media.playing || self.show_paused);
        [
            self.call.is_some().then_some(Tab::Call),
            self.timer.is_some().then_some(Tab::Timer),
            music.then_some(Tab::Music),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub fn default_tab(&self) -> Tab {
        if self.locked {
            return Tab::Music;
        }
        if !self.requests.is_empty() {
            return Tab::Claude;
        }
        let quiet = if self.media.is_some() {
            Tab::Music
        } else {
            Tab::Shelf
        };
        self.activities().first().copied().unwrap_or(quiet)
    }

    pub fn refresh(&mut self) {
        let mut surfaces = std::mem::take(&mut self.surfaces);
        for (index, surface) in surfaces.iter_mut().enumerate() {
            let front = index == self.active;
            let open = self.open.filter(|_| front);
            let scene = Painter {
                ui: self,
                place: surface.place,
                open,
            }
            .paint();
            surface.show(scene, front && self.hovering && open.is_none());
        }
        self.surfaces = surfaces;
        self.clock_round += 1;
        if self
            .surfaces
            .iter()
            .any(|surface| surface.scene.clock.is_some())
        {
            self.tick(self.clock_round);
        }
        self.follow_lyrics();
    }

    fn tick(&self, round: u32) {
        for surface in &self.surfaces {
            if let Some((label, value)) = &surface.scene.clock {
                layers::set_text(label, &value());
            }
        }
        after(1.0, move || {
            with(|ui| {
                if ui.clock_round == round {
                    ui.tick(round);
                }
            });
        });
    }

    fn follow_lyrics(&self) {
        let (Some(Tab::Music), Some(media), Some(lines)) = (self.open, &self.media, self.lines())
        else {
            return;
        };
        let position = media.position();
        let Some((next, _)) = lyrics::around(lines, position).1.filter(|_| media.playing) else {
            return;
        };
        let round = self.clock_round;
        after(next - position + 0.02, move || {
            with(|ui| {
                if ui.clock_round == round {
                    ui.refresh();
                }
            });
        });
    }

    fn front(&self) -> Option<&Surface> {
        self.surfaces.get(self.active)
    }

    fn hit(&self) -> Option<Hit> {
        self.front()?.hit().cloned()
    }

    fn inside(&self) -> bool {
        self.front().is_some_and(Surface::inside)
    }

    pub fn mouse_entered(&mut self, index: usize) {
        if self.dragging_out || (self.hovering && self.active == index) {
            return;
        }
        if self.active != index {
            self.active = index;
            if self.open != Some(Tab::Claude) {
                self.open = None;
            }
        }
        self.hovering = true;
        self.hover_round += 1;
        if self.open.is_some() {
            return;
        }
        if settings::on(Key::Haptics) {
            NSHapticFeedbackManager::defaultPerformer().performFeedbackPattern_performanceTime(
                NSHapticFeedbackPattern::Alignment,
                NSHapticFeedbackPerformanceTime::Now,
            );
        }
        self.refresh();
        if !settings::on(Key::Hover) {
            return;
        }
        let round = self.hover_round;
        after(0.28, move || {
            with(|ui| {
                if ui.hover_round == round && ui.hovering && ui.open.is_none() && ui.inside() {
                    ui.open(ui.default_tab());
                }
            });
        });
    }

    pub fn mouse_exited(&mut self, index: usize) {
        if index == self.active && !self.inside() {
            self.leave();
        }
    }

    fn leave(&mut self) {
        self.hovering = false;
        self.dragging = false;
        self.hover_round += 1;
        let round = self.hover_round;
        if let Some(surface) = self.front() {
            surface.dim();
        }
        if self.open.is_none() {
            return self.refresh();
        }
        after(0.25, move || {
            with(|ui| {
                if ui.hover_round == round && !ui.inside() && ui.open != Some(Tab::Claude) {
                    ui.open = None;
                    ui.refresh();
                }
            });
        });
    }

    pub fn mouse_moved(&self) {
        if let Some(surface) = self.front().filter(|_| self.open.is_some()) {
            surface.light();
        }
    }

    pub fn pressed_item(&self) -> Option<(Retained<NSURL>, Retained<NSImage>)> {
        let Act::Item(index) = self.hit()?.act else {
            return None;
        };
        let item = self.shelf.items.get(index)?;
        Some((item.url.clone(), item.icon.clone()))
    }

    pub fn drag_out(&mut self, active: bool) {
        self.dragging_out = active;
        if !active && !self.inside() {
            self.leave();
        }
    }

    pub fn click(&mut self) -> Option<Act> {
        let hit = self.hit()?;
        if let Some(surface) = self.front().filter(|_| self.open.is_some()) {
            surface.squeeze();
        }
        self.perform(hit.act)
    }

    pub fn perform(&mut self, act: Act) -> Option<Act> {
        match act {
            Act::Open(tab) => self.open(tab),
            Act::Command(command) => self.player.as_mut()?.send(&format!("send {command}")),
            Act::Shuffle => {
                let mode = if self.media.as_ref()?.shuffle? > 1 {
                    1
                } else {
                    3
                };
                self.player.as_mut()?.send(&format!("shuffle {mode}"));
            }
            Act::Repeat => {
                let mode = match self.media.as_ref()?.repeat? {
                    media::REPEAT_ONE => 1,
                    3 => media::REPEAT_ONE,
                    _ => 3,
                };
                self.player.as_mut()?.send(&format!("repeat {mode}"));
            }
            Act::Seek => {
                let surface = self.surfaces.get(self.active)?;
                let area = surface
                    .scene
                    .hits
                    .iter()
                    .find(|hit| hit.act == Act::Seek)?
                    .area;
                let share = ((surface.point().x - area.origin.x) / area.size.width).clamp(0.0, 1.0);
                let media = self.media.as_mut()?;
                media.elapsed = share * media.duration;
                media.timestamp = now();
                self.player
                    .as_mut()?
                    .send(&format!("seek {}", media.elapsed));
                self.refresh();
            }
            Act::Mute => {
                system::toggle_mute();
                self.refresh();
            }
            _ if self.locked => {}
            Act::Player => {
                let bundle = NSString::from_str(&self.media.as_ref()?.app);
                let workspace = NSWorkspace::sharedWorkspace();
                let url = workspace.URLForApplicationWithBundleIdentifier(&bundle)?;
                let configuration = NSWorkspaceOpenConfiguration::configuration();
                workspace.openApplicationAtURL_configuration_completionHandler(
                    &url,
                    &configuration,
                    None,
                );
            }
            Act::CallApp => {
                let pid = self.call.as_ref()?.0.pid;
                NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?
                    .activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
            }
            Act::Item(index) => {
                NSWorkspace::sharedWorkspace().openURL(&self.shelf.items.get(index)?.url);
            }
            Act::Remove(index) => {
                self.shelf.remove(index);
                self.scroll_by(0.0);
            }
            Act::Clear => {
                match self.open {
                    Some(Tab::Clips) => self.clips.clear(),
                    _ => self.shelf.clear(),
                }
                self.scroll_by(0.0);
            }
            Act::AirDrop => {
                let urls: Vec<_> = self
                    .shelf
                    .items
                    .iter()
                    .map(|item| item.url.clone())
                    .collect();
                airdrop(&urls);
            }
            Act::Clip(index) => {
                let text = self.clips.get(index)?.clone();
                clips::copy(&text);
                clips::remember(&mut self.clips, text);
                self.scroll = 0.0;
                self.refresh();
            }
            Act::Minutes(minutes) => {
                settings::set_timer_minutes(minutes);
                self.refresh();
            }
            Act::TimerStart => {
                let total = f64::from(settings::timer_minutes()) * 60.0;
                self.timer = Some(Timer {
                    total,
                    end: now() + total,
                    paused: None,
                });
                self.run_timer();
            }
            Act::TimerPause => {
                self.timer.as_mut()?.toggle();
                self.run_timer();
            }
            Act::TimerStop => {
                self.timer = None;
                self.notice = None;
                self.run_timer();
            }
            Act::CalendarAccess => match calendar::access() {
                Access::Unasked => calendar::ask(),
                _ => net::open(
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Calendars",
                ),
            },
            Act::Join(index) => net::open(self.meetings.get(index)?.link.as_ref()?),
            Act::Claude(answer) => {
                if now() - self.asked_at > MISCLICK_SECONDS && !self.requests.is_empty() {
                    self.requests.remove(0).answer(answer);
                    self.next_request();
                }
            }
            Act::Download => net::open(&self.update.as_ref()?.url),
            Act::Menu => return Some(Act::Menu),
        }
        None
    }

    fn open(&mut self, tab: Tab) {
        let tab = if self.locked { Tab::Music } else { tab };
        if self.open == Some(tab) {
            return;
        }
        self.scroll = 0.0;
        self.open = Some(tab);
        match tab {
            Tab::Shelf => {
                self.shelf.reload();
                self.request_previews();
            }
            Tab::Music => self.want_lyrics(),
            Tab::Calendar => {
                self.meetings = calendar::upcoming();
                self.remind();
            }
            _ => {}
        }
        self.refresh();
    }

    fn request_previews(&mut self) {
        for item in &mut self.shelf.items {
            if std::mem::replace(&mut item.previewed, true) {
                continue;
            }
            let path = item.path.clone();
            let done = RcBlock::new(
                move |preview: *mut QLThumbnailRepresentation, _: *mut NSError| {
                    let Some(preview) = (unsafe { preview.as_ref() }) else {
                        return;
                    };
                    let image = Picture(unsafe { preview.NSImage() });
                    let path = path.clone();
                    post(move |ui| {
                        let image = image;
                        if let Some(item) = ui.shelf.items.iter_mut().find(|item| item.path == path)
                        {
                            item.icon = image.0;
                        }
                        if ui.open == Some(Tab::Shelf) {
                            ui.refresh();
                        }
                    });
                },
            );
            unsafe {
                let request =
                    QLThumbnailGenerationRequest::initWithFileAtURL_size_scale_representationTypes(
                        QLThumbnailGenerationRequest::alloc(),
                        &item.url,
                        CGSize::new(48.0, 48.0),
                        2.0,
                        QLThumbnailGenerationRequestRepresentationTypes::Thumbnail,
                    );
                QLThumbnailGenerator::sharedGenerator()
                    .generateBestRepresentationForRequest_completionHandler(&request, &done);
            }
        }
    }

    fn scroll_by(&mut self, delta: f64) {
        let limit = match self.open {
            Some(Tab::Clips) => self.clips.len() as f64 * ROW - 96.0,
            _ => self.shelf.items.len() as f64 * TILE - SHELF_WIDTH,
        };
        self.scroll = (self.scroll + delta).clamp(0.0, limit.max(0.0));
        self.refresh();
    }

    pub fn scroll(&mut self, dx: f64, dy: f64, began: bool, ended: bool) {
        if matches!(self.open, Some(Tab::Shelf | Tab::Clips)) {
            let delta = if dx.abs() > dy.abs() { dx } else { dy };
            if delta != 0.0 {
                self.scroll_by(-delta);
            }
            return;
        }
        if began && settings::on(Key::Swipe) {
            self.swipe = Some(0.0);
        }
        if let Some(total) = &mut self.swipe {
            *total += dx;
            let total = *total;
            if total.abs() > 45.0 && self.media.is_some() {
                self.swipe = None;
                if let Some(surface) = self.front() {
                    surface.nudge(total.signum() * 14.0);
                }
                self.perform(Act::Command(if total < 0.0 {
                    media::NEXT
                } else {
                    media::PREVIOUS
                }));
            }
        }
        if ended {
            self.swipe = None;
        }
    }

    pub fn drag_entered(&mut self, index: usize) -> bool {
        if self.locked || self.dragging_out {
            return false;
        }
        self.active = index;
        self.dragging = true;
        self.hovering = true;
        self.hover_round += 1;
        if self.open == Some(Tab::Shelf) {
            self.refresh();
        } else {
            self.open(Tab::Shelf);
        }
        true
    }

    pub fn drag_left(&mut self) {
        self.leave();
    }

    pub fn dropping_on_airdrop(&self) -> bool {
        self.front()
            .is_some_and(|surface| contains(Painter::airdrop_area(surface.place), surface.point()))
    }

    pub fn dropped(&mut self, urls: &[Retained<NSURL>]) {
        self.dragging = false;
        for url in urls {
            self.shelf.add(url);
        }
        self.request_previews();
        self.refresh();
        if !self.inside() {
            self.leave();
        }
    }

    pub fn demo(&mut self, step: u32) {
        let real = self.power;
        match step {
            0 => {
                self.power = Power {
                    percent: 64.0,
                    plugged: true,
                    charging: true,
                };
                self.notify(self.power_notice());
                self.power = real;
            }
            1 => self.event(Event::LowPower(true)),
            2 => {
                let name = t("Nie przeszkadzać", "Do Not Disturb").into();
                self.event(Event::Focus(Some(Focus {
                    name,
                    symbol: "moon.fill".into(),
                })));
                self.focus = None;
            }
            3 => self.event(Event::Headphones("AirPods Pro".into())),
            4 => self.event(Event::Volume(0.6, false)),
            5 => self.event(Event::Call(Some(Call {
                pid: std::process::id() as i32,
                name: "Demo".into(),
            }))),
            6 => self.open(Tab::Call),
            7 => self.open(Tab::Music),
            8 => self.open(Tab::Shelf),
            9 => self.open(Tab::Timer),
            10 => self.open(Tab::Calendar),
            _ => {
                self.open = None;
                self.event(Event::Call(None));
                return;
            }
        }
        after(3.4, move || {
            with(|ui| ui.demo(step + 1));
        });
    }
}

struct Picture(Retained<NSImage>);
unsafe impl Send for Picture {}

fn state(on: bool, tint: Rgb) -> Value {
    Value::Text(
        if on {
            t("Włączone", "On")
        } else {
            t("Wyłączone", "Off")
        }
        .into(),
        tint,
    )
}

pub fn airdrop(urls: &[Retained<NSURL>]) {
    if urls.is_empty() {
        return;
    }
    let urls: Vec<_> = urls
        .iter()
        .map(|url| Retained::into_super(url.retain()))
        .collect();
    if let Some(service) =
        NSSharingService::sharingServiceNamed(unsafe { NSSharingServiceNameSendViaAirDrop })
    {
        unsafe { service.performWithItems(NSArray::from_retained_slice(&urls).cast_unchecked()) };
    }
}

#[cfg(feature = "e2e")]
impl Island {
    pub fn surface(&self) -> &Surface {
        &self.surfaces[self.active]
    }

    pub fn opened(&self) -> Option<Tab> {
        self.open
    }

    pub fn set_timer(&mut self, seconds: f64) {
        self.timer = Some(Timer {
            total: seconds,
            end: now() + seconds,
            paused: None,
        });
        self.run_timer();
    }

    pub fn plan(&mut self, meetings: Vec<Meeting>) {
        self.meetings = meetings;
        self.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paused_timer_keeps_its_time() {
        let mut timer = Timer {
            total: 60.0,
            end: now() + 30.0,
            paused: None,
        };
        timer.toggle();
        let left = timer.left();
        assert!((29.0..=30.0).contains(&left));
        timer.end = 0.0;
        assert_eq!(timer.left(), left);
        timer.toggle();
        assert!((timer.left() - left).abs() < 0.5);
    }
}
