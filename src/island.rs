use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSHapticFeedbackManager, NSHapticFeedbackPattern,
    NSHapticFeedbackPerformanceTime, NSHapticFeedbackPerformer, NSImage, NSPanel,
    NSRunningApplication, NSApplicationActivationOptions, NSScreen, NSSharingService,
    NSSharingServiceNameSendViaAirDrop, NSWindowCollectionBehavior, NSWindowStyleMask,
    NSWorkspace, NSWorkspaceOpenConfiguration,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSString, NSURL};
use objc2_quartz_core::{
    CALayer, CATextLayer, kCACornerCurveContinuous, CACornerMask,
};
use objc2_quick_look_thumbnailing::{
    QLThumbnailGenerationRequest, QLThumbnailGenerationRequestRepresentationTypes,
    QLThumbnailGenerator, QLThumbnailRepresentation,
};

use crate::layers::{
    self, Align, BLUE, CLOSE, GRAY, GREEN, OPEN, PURPLE, RED, Rgb, Spring, Type, WHITE,
    Weight, YELLOW, rect, still,
};
use crate::media::{self, Media, Player};
use crate::shelf::Shelf;
use crate::system::{self, Call, Event, Focus, Power};
use crate::view::{Backdrop, Sensor};
use crate::{after, lock, t, with};

const CANVAS: CGSize = CGSize { width: 760.0, height: 320.0 };
const WIDTH: f64 = 440.0;
const HALF: f64 = WIDTH / 2.0;
const EAR: f64 = 6.0;
const TILE: f64 = 76.0;
const SHELF_LEFT: f64 = -100.0;
const SHELF_WIDTH: f64 = 304.0;
const NOTICE_SECONDS: f64 = 2.8;
const PAUSED_SECONDS: f64 = 8.0;

const TITLE: Type = Type { size: 15.0, weight: Weight::Semibold, tint: WHITE };
const BODY: Type = Type { size: 13.0, weight: Weight::Regular, tint: GRAY };
const WING: Type = Type { size: 13.0, weight: Weight::Medium, tint: WHITE };
const SMALL: Type = Type { size: 10.5, weight: Weight::Medium, tint: GRAY };

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab {
    Music,
    Call,
    Shelf,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Idle,
    Music,
    Call,
    Notice(u32),
    Open(Tab),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Open(Tab),
    Command(i32),
    Seek,
    Player,
    Mute,
    CallApp,
    Item(usize),
    Remove(usize),
    AirDrop,
    Clear,
    Menu,
}

#[derive(Clone)]
pub struct Hit {
    pub area: CGRect,
    pub act: Act,
    pub label: String,
}

enum Value {
    None,
    Text(String, Rgb),
    Battery(f64, Rgb),
}

struct Notice {
    symbol: String,
    tint: Rgb,
    title: String,
    value: Value,
}

enum Clock {
    Call(Retained<CATextLayer>),
    Track(Retained<CATextLayer>, Retained<CATextLayer>),
}

struct Scene {
    kind: Kind,
    size: CGSize,
    radius: f64,
    content: Retained<CALayer>,
    hits: Vec<Hit>,
    clock: Option<Clock>,
    bubble: bool,
}

pub struct Island {
    display: Retained<NSPanel>,
    sensor: Retained<NSPanel>,
    view: Retained<Sensor>,
    shell: Retained<CALayer>,
    clip: Retained<CALayer>,
    ears: [Retained<CALayer>; 2],
    bubble: Retained<CALayer>,
    glow: Retained<CALayer>,
    scene: Scene,
    notch: CGSize,
    top: CGPoint,
    player: Option<Player>,
    media: Option<Media>,
    show_paused: bool,
    call: Option<(Call, f64)>,
    power: Power,
    focus: Option<Focus>,
    notice: Option<Notice>,
    notice_id: u32,
    open: Option<Tab>,
    hovering: bool,
    dragging: bool,
    dragging_out: bool,
    locked: bool,
    shelf: Shelf,
    scroll: f64,
    swipe: Option<f64>,
    hover_id: u32,
    pause_id: u32,
    clock_id: u32,
}

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs_f64()
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

fn panel(mtm: MainThreadMarker) -> Retained<NSPanel> {
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        CGRect::new(CGPoint::ZERO, CGSize::new(10.0, 10.0)),
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    panel.setHidesOnDeactivate(false);
    panel.setCanHide(false);
    panel.setLevel(objc2_app_kit::NSMainMenuWindowLevel + 3);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    panel
}

fn geometry(mtm: MainThreadMarker) -> Option<(CGSize, CGPoint)> {
    let screens = NSScreen::screens(mtm);
    let notched = screens.iter().find(|screen| screen.safeAreaInsets().top > 0.0);
    let screen = notched.or_else(|| screens.firstObject())?;
    let frame = screen.frame();
    let top = frame.origin.y + frame.size.height;
    let (left, right) = (screen.auxiliaryTopLeftArea(), screen.auxiliaryTopRightArea());
    if screen.safeAreaInsets().top > 0.0 && right.origin.x > left.origin.x {
        let start = left.origin.x + left.size.width;
        let size = CGSize::new(right.origin.x - start, screen.safeAreaInsets().top);
        return Some((size, CGPoint::new(start + size.width / 2.0, top)));
    }
    Some((CGSize::new(150.0, 26.0), CGPoint::new(frame.origin.x + frame.size.width / 2.0, top)))
}

fn body_bounds(size: CGSize) -> CGRect {
    CGRect::new(CGPoint::new(-size.width / 2.0, -size.height), size)
}

impl Island {
    pub fn new(mtm: MainThreadMarker) -> Island {
        let (notch, top) = geometry(mtm).unwrap_or((CGSize::new(150.0, 26.0), CGPoint::ZERO));
        let display = panel(mtm);
        display.setIgnoresMouseEvents(true);
        let backdrop = Backdrop::new(mtm);
        let root = CALayer::new();
        backdrop.setLayer(Some(&root));
        backdrop.setWantsLayer(true);
        display.setContentView(Some(&backdrop));

        let sensor = panel(mtm);
        sensor.setIgnoresMouseEvents(false);
        sensor.setAcceptsMouseMovedEvents(true);
        let view = Sensor::new(mtm);
        sensor.setContentView(Some(&view));

        let body = || {
            let layer = CALayer::new();
            layer.setAnchorPoint(CGPoint::new(0.5, 1.0));
            layer.setBounds(body_bounds(notch));
            layer.setPosition(CGPoint::new(CANVAS.width / 2.0, CANVAS.height));
            layer.setBackgroundColor(Some(&layers::color((0.0, 0.0, 0.0), 1.0)));
            layer.setCornerRadius(9.0);
            layer.setCornerCurve(unsafe { kCACornerCurveContinuous });
            layer.setMaskedCorners(CACornerMask::LayerMinXMinYCorner | CACornerMask::LayerMaxXMinYCorner);
            layer
        };
        let (shell, clip) = (body(), body());
        clip.setMasksToBounds(true);
        shell.setShadowColor(Some(&layers::color((0.0, 0.0, 0.0), 1.0)));
        shell.setShadowRadius(14.0);
        shell.setShadowOffset(CGSize::new(0.0, -5.0));
        let ears = [layers::ear(EAR, true), layers::ear(EAR, false)];
        for (ear, side) in ears.iter().zip([-0.5, 0.5]) {
            ear.setPosition(CGPoint::new(CANVAS.width / 2.0 + side * notch.width, CANVAS.height));
        }
        let bubble = CALayer::new();
        bubble.setBackgroundColor(Some(&layers::color((0.0, 0.0, 0.0), 1.0)));
        bubble.setOpacity(0.0);
        let glow = layers::fill(rect(0.0, 0.0, 10.0, 10.0), WHITE, 0.14, 10.0);
        glow.setOpacity(0.0);

        still(|| {
            root.addSublayer(&bubble);
            root.addSublayer(&shell);
            for ear in &ears {
                root.addSublayer(ear);
            }
            root.addSublayer(&clip);
            clip.addSublayer(&glow);
        });

        let island = Island {
            display,
            sensor,
            view,
            shell,
            clip,
            ears,
            bubble,
            glow,
            scene: Scene {
                kind: Kind::Idle,
                size: notch,
                radius: 9.0,
                content: layers::group(),
                hits: Vec::new(),
                clock: None,
                bubble: false,
            },
            notch,
            top,
            player: None,
            media: None,
            show_paused: false,
            call: None,
            power: system::power().unwrap_or_default(),
            focus: None,
            notice: None,
            notice_id: 0,
            open: None,
            hovering: false,
            dragging: false,
            dragging_out: false,
            locked: system::locked(),
            shelf: Shelf::load(),
            scroll: 0.0,
            swipe: None,
            hover_id: 0,
            pause_id: 0,
            clock_id: 0,
        };
        island.place();
        island.display.orderFrontRegardless();
        island.sensor.orderFrontRegardless();
        lock::raise(&[&island.display, &island.sensor]);
        island
    }

    fn place(&self) {
        let origin = CGPoint::new(self.top.x - CANVAS.width / 2.0, self.top.y - CANVAS.height);
        self.display.setFrame_display(CGRect::new(origin, CANVAS), true);
    }

    pub fn screens_changed(&mut self, mtm: MainThreadMarker) {
        if let Some((notch, top)) = geometry(mtm)
            && (notch, top) != (self.notch, self.top)
        {
            (self.notch, self.top) = (notch, top);
            self.place();
            self.update();
        }
    }

    pub fn start_player(&mut self) {
        self.player = Player::start(
            |line| {
                crate::post(move |ui| {
                    let media = Media::parse(&line, ui.media.as_ref());
                    ui.media_changed(media);
                });
            },
            || crate::post(Island::start_player),
        );
    }

    fn media_changed(&mut self, media: Option<Media>) {
        let was_playing = self.media.as_ref().is_some_and(|media| media.playing);
        let playing = media.as_ref().is_some_and(|media| media.playing);
        self.media = media;
        if playing {
            self.show_paused = true;
            self.pause_id += 1;
        } else if was_playing {
            self.pause_id += 1;
            let id = self.pause_id;
            after(PAUSED_SECONDS, move || {
                with(|ui| {
                    if ui.pause_id == id {
                        ui.show_paused = false;
                        ui.update();
                    }
                });
            });
        }
        if self.open == Some(Tab::Music) && self.media.is_none() && self.call.is_some() {
            self.open = Some(Tab::Call);
        }
        self.update();
    }

    pub fn event(&mut self, event: Event) {
        match event {
            Event::Power(power) => {
                let old = std::mem::replace(&mut self.power, power);
                if power.plugged != old.plugged {
                    self.notify(self.power_notice());
                } else if !power.plugged
                    && [20.0, 10.0, 5.0].iter().any(|&limit| old.percent > limit && power.percent <= limit)
                {
                    self.notify(Notice {
                        symbol: "battery.25percent".into(),
                        tint: RED,
                        title: t("Słaba bateria", "Low Battery").into(),
                        value: Value::Battery(power.percent, RED),
                    });
                } else if power != old && self.open.is_some() {
                    self.update();
                }
            }
            Event::LowPower(on) => {
                let tint = if on { YELLOW } else { GRAY };
                self.notify(Notice {
                    symbol: "battery.50percent".into(),
                    tint,
                    title: t("Niskie zużycie", "Low Power").into(),
                    value: Value::Text(state(on), tint),
                });
            }
            Event::Focus(focus) => {
                let on = focus.is_some();
                let old = std::mem::replace(&mut self.focus, focus.clone());
                if let Some(focus) = focus.or(old) {
                    let tint = if on { PURPLE } else { GRAY };
                    self.notify(Notice {
                        symbol: focus.symbol,
                        tint,
                        title: focus.name,
                        value: Value::Text(state(on), tint),
                    });
                }
            }
            Event::Headphones(name) => self.notify(Notice {
                symbol: if name.contains("AirPods") { "airpods" } else { "headphones" }.into(),
                tint: WHITE,
                title: name,
                value: Value::Text(t("Połączono", "Connected").into(), GREEN),
            }),
            Event::Call(call) => {
                self.call = call.map(|call| (call, now()));
                if self.open == Some(Tab::Call) && self.call.is_none() {
                    self.open = Some(Tab::Music);
                }
                self.update();
            }
            Event::Locked(locked) => {
                self.locked = locked;
                self.open = None;
                self.hovering = false;
                self.notify(Notice {
                    symbol: if locked { "lock.fill" } else { "lock.open.fill" }.into(),
                    tint: WHITE,
                    title: String::new(),
                    value: Value::None,
                });
            }
        }
    }

    fn power_notice(&self) -> Notice {
        let Power { percent, plugged, charging } = self.power;
        if plugged {
            Notice {
                symbol: "bolt.fill".into(),
                tint: GREEN,
                title: if charging { t("Ładowanie", "Charging") } else { t("Podłączono", "Plugged In") }.into(),
                value: Value::Battery(percent, GREEN),
            }
        } else {
            Notice {
                symbol: "powerplug.fill".into(),
                tint: GRAY,
                title: t("Odłączono", "Unplugged").into(),
                value: Value::Battery(percent, if percent <= 20.0 { RED } else { WHITE }),
            }
        }
    }

    fn notify(&mut self, notice: Notice) {
        self.notice = Some(notice);
        self.notice_id += 1;
        let id = self.notice_id;
        self.update();
        after(NOTICE_SECONDS, move || {
            with(|ui| {
                if ui.notice_id == id {
                    ui.notice = None;
                    ui.update();
                }
            });
        });
    }

    fn visible_media(&self) -> Option<&Media> {
        self.media.as_ref().filter(|media| media.playing || self.show_paused)
    }

    fn build(&self) -> Scene {
        let kind = match (self.open, &self.notice, &self.call, self.visible_media()) {
            (Some(tab), ..) => Kind::Open(tab),
            (None, Some(_), ..) => Kind::Notice(self.notice_id),
            (None, None, Some(_), _) => Kind::Call,
            (None, None, None, Some(_)) => Kind::Music,
            _ => Kind::Idle,
        };
        let side = self.notch.height + 8.0;
        let mut scene = Scene {
            kind,
            size: CGSize::new(self.notch.width + 2.0 * side, self.notch.height),
            radius: 11.0,
            content: layers::group(),
            hits: Vec::new(),
            clock: None,
            bubble: false,
        };
        let middle = self.notch.height / 2.0;
        let wing = self.notch.width / 2.0 + side / 2.0 - 1.0;
        match kind {
            Kind::Idle => {
                scene.size = self.notch;
                scene.radius = 9.0;
                scene.hits.push(self.whole(self.notch, self.default_tab()));
            }
            Kind::Music => {
                if let Some(media) = self.visible_media() {
                    let art = self.notch.height - 10.0;
                    self.artwork(&scene.content, media, rect(-wing - art / 2.0, middle - art / 2.0, art, art), 6.0);
                    scene.content.addSublayer(&layers::equalizer((wing, middle), art * 0.7, media.tint, media.playing));
                }
                scene.hits.push(self.whole(scene.size, Tab::Music));
            }
            Kind::Call => {
                if let Some((_, since)) = &self.call {
                    let width = side.max(50.0);
                    scene.size.width = self.notch.width + 2.0 * width;
                    let wing = self.notch.width / 2.0 + width / 2.0 - 1.0;
                    scene.content.addSublayer(&layers::symbol("phone.fill", 14.0, GREEN, (-wing, middle)));
                    let label = layers::text(
                        &clock(now() - since),
                        Type { tint: GREEN, ..WING },
                        rect(wing - width / 2.0, middle - 8.0, width, 17.0),
                        Align::Center,
                    );
                    scene.content.addSublayer(&label);
                    scene.clock = Some(Clock::Call(label));
                    scene.bubble = self.visible_media().is_some();
                }
                scene.hits.push(self.whole(scene.size, Tab::Call));
            }
            Kind::Notice(_) => {
                if let Some(notice) = &self.notice {
                    self.build_notice(&mut scene, notice);
                }
            }
            Kind::Open(tab) => {
                scene.size = CGSize::new(WIDTH, self.notch.height + 122.0);
                scene.radius = 30.0;
                self.build_header(&mut scene, tab);
                match tab {
                    Tab::Music => self.build_music(&mut scene),
                    Tab::Call => self.build_call(&mut scene),
                    Tab::Shelf => self.build_shelf(&mut scene),
                }
            }
        }
        scene
    }

    fn whole(&self, size: CGSize, tab: Tab) -> Hit {
        Hit {
            area: body_bounds(size),
            act: Act::Open(tab),
            label: t("Otwórz wyspę", "Open the island").into(),
        }
    }

    fn default_tab(&self) -> Tab {
        if self.call.is_some() && !self.locked {
            Tab::Call
        } else if self.media.is_some() || self.locked {
            Tab::Music
        } else {
            Tab::Shelf
        }
    }

    fn artwork(&self, parent: &CALayer, media: &Media, frame: CGRect, radius: f64) {
        if let Some(artwork) = &media.artwork {
            parent.addSublayer(&layers::image(artwork, frame, radius));
        } else {
            let center = (
                frame.origin.x + frame.size.width / 2.0,
                -(frame.origin.y + frame.size.height / 2.0),
            );
            parent.addSublayer(&layers::fill(frame, WHITE, 0.14, radius));
            parent.addSublayer(&layers::symbol("music.note", frame.size.width * 0.42, GRAY, center));
        }
    }

    fn build_notice(&self, scene: &mut Scene, notice: &Notice) {
        let middle = self.notch.height / 2.0;
        let title = if notice.title.is_empty() { 0.0 } else { layers::measure(&notice.title, WING).min(170.0) + 8.0 };
        let left = 14.0 + 18.0 + title + 8.0;
        let percent = |value: f64| format!("{}%", value.round());
        let right = match &notice.value {
            Value::None => 0.0,
            Value::Text(text, _) => layers::measure(text, WING) + 24.0,
            Value::Battery(value, _) => layers::measure(&percent(*value), WING) + 60.0,
        };
        let side = left.max(right);
        let edge = self.notch.width / 2.0 + side;
        scene.size.width = 2.0 * edge;
        scene.content.addSublayer(&layers::symbol(&notice.symbol, 14.0, notice.tint, (-edge + 23.0, middle)));
        if title > 0.0 {
            scene.content.addSublayer(&layers::text(
                &notice.title,
                WING,
                rect(-edge + 38.0, middle - 8.0, title, 17.0),
                Align::Left,
            ));
        }
        match &notice.value {
            Value::None => {}
            Value::Text(text, tint) => scene.content.addSublayer(&layers::text(
                text,
                Type { tint: *tint, ..WING },
                rect(edge - side, middle - 8.0, side - 14.0, 17.0),
                Align::Right,
            )),
            Value::Battery(value, tint) => {
                scene.content.addSublayer(&layers::text(
                    &percent(*value),
                    Type { tint: *tint, ..WING },
                    rect(edge - side, middle - 8.0, side - 46.0, 17.0),
                    Align::Right,
                ));
                scene.content.addSublayer(&layers::battery((edge - 26.0, middle), *value, *tint, true));
            }
        }
        scene.hits.push(self.whole(scene.size, self.default_tab()));
    }

    fn button(&self, scene: &mut Scene, symbol: &str, points: f64, tint: Rgb, center: (f64, f64), reach: f64, act: Act, label: &str) {
        scene.content.addSublayer(&layers::symbol(symbol, points, tint, center));
        scene.hits.push(Hit {
            area: rect(center.0 - reach, center.1 - reach, 2.0 * reach, 2.0 * reach),
            act,
            label: label.into(),
        });
    }

    fn build_header(&self, scene: &mut Scene, selected: Tab) {
        if self.locked {
            return;
        }
        let middle = self.notch.height / 2.0;
        let mut x = -HALF + 28.0;
        let tabs = [
            (Tab::Music, "music.note", t("Muzyka", "Music")),
            (Tab::Shelf, "tray.full.fill", t("Schowek", "Shelf")),
            (Tab::Call, "phone.fill", t("Rozmowa", "Call")),
        ];
        for (tab, symbol, label) in tabs {
            if tab == Tab::Call && self.call.is_none() {
                continue;
            }
            if tab == selected {
                scene.content.addSublayer(&layers::fill(rect(x - 15.0, middle - 11.0, 30.0, 22.0), WHITE, 0.16, 11.0));
            }
            let tint = if tab == selected { WHITE } else { GRAY };
            self.button(scene, symbol, 12.0, tint, (x, middle), 14.0, Act::Open(tab), label);
            x += 33.0;
        }
        let tint = match self.power {
            Power { plugged: true, .. } => GREEN,
            Power { percent, .. } if percent <= 20.0 => RED,
            _ if system::low_power() => YELLOW,
            _ => WHITE,
        };
        scene.content.addSublayer(&layers::battery((HALF - 62.0, middle), self.power.percent, tint, false));
        self.button(scene, "gearshape.fill", 12.0, GRAY, (HALF - 26.0, middle), 14.0, Act::Menu, t("Ustawienia", "Settings"));
        if selected == Tab::Shelf && !self.shelf.items.is_empty() {
            self.button(scene, "trash.fill", 11.0, GRAY, (HALF - 98.0, middle), 13.0, Act::Clear, t("Wyczyść schowek", "Clear the shelf"));
        }
    }

    fn build_music(&self, scene: &mut Scene) {
        let top = self.notch.height + 8.0;
        let Some(media) = &self.media else {
            scene.content.addSublayer(&layers::symbol("music.note", 26.0, GRAY, (0.0, top + 34.0)));
            scene.content.addSublayer(&layers::text(
                t("Nic teraz nie gra", "Nothing is playing"),
                BODY,
                rect(-HALF, top + 60.0, WIDTH, 18.0),
                Align::Center,
            ));
            return;
        };
        let frame = rect(-HALF + 18.0, top, 96.0, 96.0);
        self.artwork(&scene.content, media, frame, 14.0);
        if !self.locked {
            scene.hits.push(Hit { area: frame, act: Act::Player, label: t("Otwórz odtwarzacz", "Open the player").into() });
        }
        let left = -HALF + 130.0;
        let right = HALF - 20.0;
        scene.content.addSublayer(&layers::text(&media.title, TITLE, rect(left, top + 1.0, right - left - 34.0, 20.0), Align::Left));
        scene.content.addSublayer(&layers::text(&media.artist, BODY, rect(left, top + 20.0, right - left - 34.0, 18.0), Align::Left));
        scene.content.addSublayer(&layers::equalizer((right - 10.0, top + 18.0), 20.0, media.tint, media.playing));

        if (1.0..86_400.0).contains(&media.duration) {
            let position = media.position();
            let bar = (left + 38.0, right - 38.0);
            let width = bar.1 - bar.0;
            let y = top + 49.0;
            let track = layers::fill(rect(bar.0, y, width, 5.0), WHITE, 0.2, 2.5);
            let level = layers::fill(rect(0.0, 0.0, 0.0, 5.0), WHITE, 0.95, 2.5);
            level.setAnchorPoint(CGPoint::new(0.0, 0.0));
            level.setPosition(CGPoint::ZERO);
            level.setBounds(CGRect::new(CGPoint::ZERO, CGSize::new(width * position / media.duration, 5.0)));
            if media.playing {
                layers::grow_width(&level, width * position / media.duration, width, media.duration - position);
            }
            track.addSublayer(&level);
            track.setMasksToBounds(true);
            scene.content.addSublayer(&track);
            let start = layers::text(&clock(position), SMALL, rect(left, y - 4.5, 34.0, 14.0), Align::Left);
            let end = layers::text(&clock(media.duration), SMALL, rect(right - 34.0, y - 4.5, 34.0, 14.0), Align::Right);
            scene.content.addSublayer(&start);
            scene.content.addSublayer(&end);
            scene.hits.push(Hit { area: rect(bar.0, y - 7.0, width, 19.0), act: Act::Seek, label: t("Przewiń", "Seek").into() });
            if media.playing {
                scene.clock = Some(Clock::Track(start, end));
            }
        }
        let center = (left + right) / 2.0;
        let y = top + 80.0;
        self.button(scene, "backward.fill", 17.0, WHITE, (center - 58.0, y), 17.0, Act::Command(media::PREVIOUS), t("Poprzedni", "Previous"));
        let (symbol, label) = if media.playing { ("pause.fill", t("Pauza", "Pause")) } else { ("play.fill", t("Odtwórz", "Play")) };
        self.button(scene, symbol, 24.0, WHITE, (center, y), 19.0, Act::Command(media::TOGGLE), label);
        self.button(scene, "forward.fill", 17.0, WHITE, (center + 58.0, y), 17.0, Act::Command(media::NEXT), t("Następny", "Next"));
    }

    fn build_call(&self, scene: &mut Scene) {
        let Some((call, since)) = &self.call else {
            return;
        };
        let top = self.notch.height + 24.0;
        let frame = rect(-HALF + 24.0, top, 60.0, 60.0);
        match NSRunningApplication::runningApplicationWithProcessIdentifier(call.pid).and_then(|app| app.icon()) {
            Some(icon) => scene.content.addSublayer(&layers::image(&icon, frame, 0.0)),
            None => {
                scene.content.addSublayer(&layers::fill(frame, GREEN, 1.0, 14.0));
                scene.content.addSublayer(&layers::symbol("phone.fill", 26.0, WHITE, (-HALF + 54.0, top + 30.0)));
            }
        }
        scene.content.addSublayer(&layers::text(&call.name, TITLE, rect(-HALF + 98.0, top + 9.0, 170.0, 20.0), Align::Left));
        let label = layers::text(&clock(now() - since), Type { tint: GREEN, ..BODY }, rect(-HALF + 98.0, top + 30.0, 170.0, 18.0), Align::Left);
        scene.content.addSublayer(&label);
        scene.clock = Some(Clock::Call(label));
        let y = top + 30.0;
        if let Some(muted) = system::muted() {
            let x = HALF - 104.0;
            let (tint, alpha) = if muted { (RED, 1.0) } else { (WHITE, 0.16) };
            scene.content.addSublayer(&layers::fill(rect(x - 23.0, y - 23.0, 46.0, 46.0), tint, alpha, 23.0));
            let (symbol, label) = if muted {
                ("mic.slash.fill", t("Włącz mikrofon", "Unmute the microphone"))
            } else {
                ("mic.fill", t("Wycisz mikrofon", "Mute the microphone"))
            };
            self.button(scene, symbol, 18.0, WHITE, (x, y), 23.0, Act::Mute, label);
        }
        let x = HALF - 47.0;
        scene.content.addSublayer(&layers::fill(rect(x - 23.0, y - 23.0, 46.0, 46.0), GREEN, 1.0, 23.0));
        self.button(scene, "arrow.up.forward", 18.0, WHITE, (x, y), 23.0, Act::CallApp, t("Otwórz aplikację", "Open the app"));
    }

    fn airdrop_area(&self) -> CGRect {
        rect(-HALF + 18.0, self.notch.height + 8.0, 90.0, 96.0)
    }

    fn build_shelf(&self, scene: &mut Scene) {
        let top = self.notch.height + 8.0;
        let zone = self.airdrop_area();
        let center = zone.origin.x + zone.size.width / 2.0;
        scene.content.addSublayer(&layers::dashed(zone, 16.0, BLUE, 0.8));
        scene.content.addSublayer(&layers::symbol("airplay.audio", 24.0, BLUE, (center, top + 40.0)));
        scene.content.addSublayer(&layers::text("AirDrop", Type { tint: BLUE, ..SMALL }, rect(zone.origin.x, top + 66.0, zone.size.width, 14.0), Align::Center));
        scene.hits.push(Hit { area: zone, act: Act::AirDrop, label: t("Wyślij wszystko przez AirDrop", "Send everything with AirDrop").into() });

        let frame = rect(SHELF_LEFT, top, SHELF_WIDTH, 96.0);
        if self.shelf.items.is_empty() {
            scene.content.addSublayer(&layers::dashed(frame, 16.0, WHITE, if self.dragging { 0.8 } else { 0.35 }));
            scene.content.addSublayer(&layers::symbol("tray.and.arrow.down.fill", 22.0, GRAY, (SHELF_LEFT + SHELF_WIDTH / 2.0, top + 38.0)));
            scene.content.addSublayer(&layers::text(t("Upuść tu pliki", "Drop files here"), BODY, rect(SHELF_LEFT, top + 60.0, SHELF_WIDTH, 18.0), Align::Center));
            return;
        }
        let list = layers::fill(frame, WHITE, if self.dragging { 0.16 } else { 0.07 }, 16.0);
        list.setMasksToBounds(true);
        scene.content.addSublayer(&list);
        for (index, item) in self.shelf.items.iter().enumerate() {
            let x = index as f64 * TILE - self.scroll;
            if x < -TILE || x > SHELF_WIDTH {
                continue;
            }
            let icon = CGRect::new(CGPoint::new(x + 14.0, 35.0), CGSize::new(48.0, 48.0));
            list.addSublayer(&layers::image(&item.icon, icon, 0.0));
            list.addSublayer(&layers::text(
                &item.name(),
                Type { tint: WHITE, ..SMALL },
                CGRect::new(CGPoint::new(x + 4.0, 13.0), CGSize::new(TILE - 8.0, 14.0)),
                Align::Center,
            ));
            let visible = |left: f64, right: f64| {
                let (left, right) = (left.max(0.0), right.min(SHELF_WIDTH));
                (right - left > 8.0).then(|| (SHELF_LEFT + left, right - left))
            };
            if let Some((x, width)) = visible(x, x + TILE) {
                scene.hits.push(Hit { area: rect(x, top, width, 96.0), act: Act::Item(index), label: item.name() });
            }
            if let Some((left, width)) = visible(x + 54.0, x + 74.0) {
                let badge = CGRect::new(CGPoint::new(x + 56.0, 72.0), CGSize::new(16.0, 16.0));
                list.addSublayer(&layers::fill(badge, (0.3, 0.3, 0.32), 1.0, 8.0));
                list.addSublayer(&layers::symbol("xmark", 7.5, WHITE, (x + 64.0, -80.0)));
                scene.hits.push(Hit {
                    area: rect(left, top + 6.0, width, 20.0),
                    act: Act::Remove(index),
                    label: format!("{} {}", t("Usuń ze schowka", "Remove from the shelf"), item.name()),
                });
            }
        }
    }

    pub fn update(&mut self) {
        let mut scene = self.build();
        let changed = scene.kind != self.scene.kind;
        let opening = scene.size.height > self.scene.size.height || scene.size.width > self.scene.size.width;
        let tuning = if opening { OPEN } else { CLOSE };
        if self.hovering && self.open.is_none() {
            scene.size.width += 10.0;
            scene.size.height += 4.0;
        }
        scene.content.setPosition(CGPoint::new(0.0, 0.0));
        let old = std::mem::replace(&mut self.scene, scene);
        still(|| self.clip.addSublayer(&self.scene.content));
        if changed {
            layers::vanish(old.content);
            layers::appear(&self.scene.content);
            layers::fade(&self.glow, 0.0, 0.1);
        } else {
            still(|| old.content.removeFromSuperlayer());
        }
        self.shape(tuning);
        self.update_bubble(old.bubble);
        self.place_sensor();
        self.view.set_hits(&self.scene.hits, self.top);
        self.clock_id += 1;
        if self.scene.clock.is_some() {
            self.tick(self.clock_id);
        }
    }

    fn shape(&self, tuning: Spring) {
        let Scene { size, radius, .. } = self.scene;
        for layer in [&self.shell, &self.clip] {
            layers::spring_bounds(layer, body_bounds(size), tuning);
            layers::spring_radius(layer, radius, tuning);
        }
        for (ear, side) in self.ears.iter().zip([-0.5, 0.5]) {
            layers::spring_position(ear, CGPoint::new(CANVAS.width / 2.0 + side * size.width, CANVAS.height), tuning);
        }
        let shadow = if self.open.is_some() { 0.55 } else { 0.0 };
        if self.shell.shadowOpacity() != shadow {
            still(|| self.shell.setShadowOpacity(shadow));
        }
    }

    fn bubble_area(&self) -> CGRect {
        let size = self.notch.height - 2.0;
        rect(self.scene.size.width / 2.0 + 12.0, 1.0, size, size)
    }

    fn update_bubble(&mut self, was_visible: bool) {
        let visible = self.scene.bubble;
        let area = self.bubble_area();
        let size = area.size.width;
        let shown = CGPoint::new(CANVAS.width / 2.0 + area.origin.x + size / 2.0, CANVAS.height + area.origin.y + size / 2.0);
        let hidden = CGPoint::new(CANVAS.width / 2.0 + self.notch.width / 2.0 - size, shown.y);
        still(|| {
            self.bubble.setBounds(CGRect::new(CGPoint::ZERO, area.size));
            self.bubble.setCornerRadius(size / 2.0);
            if !was_visible {
                self.bubble.setPosition(hidden);
            }
            if visible {
                unsafe { self.bubble.setSublayers(None) };
                if let Some(media) = self.visible_media() {
                    let art = CGRect::new(CGPoint::new(4.0, 4.0), CGSize::new(size - 8.0, size - 8.0));
                    self.artwork(&self.bubble, media, art, (size - 8.0) / 2.0);
                }
            }
        });
        if visible {
            self.scene.hits.push(Hit { area, act: Act::Open(Tab::Music), label: t("Muzyka", "Music").into() });
        }
        if visible != was_visible {
            layers::fade(&self.bubble, if visible { 1.0 } else { 0.0 }, 0.2);
        }
        layers::spring_position(&self.bubble, if visible { shown } else { hidden }, OPEN);
    }

    fn place_sensor(&self) {
        let CGSize { width, height } = self.scene.size;
        let extra = if self.scene.bubble { self.bubble_area().size.width + 14.0 } else { 0.0 };
        let frame = CGRect::new(
            CGPoint::new(self.top.x - width / 2.0, self.top.y - height),
            CGSize::new(width + extra, height + 1.0),
        );
        if self.sensor.frame() != frame {
            self.sensor.setFrame_display(frame, false);
        }
    }

    fn tick(&self, id: u32) {
        match &self.scene.clock {
            Some(Clock::Call(label)) => {
                if let Some((_, since)) = &self.call {
                    layers::set_text(label, &clock(now() - since));
                }
            }
            Some(Clock::Track(start, end)) => {
                if let Some(media) = &self.media {
                    layers::set_text(start, &clock(media.position()));
                    layers::set_text(end, &clock(media.duration));
                }
            }
            None => return,
        }
        after(1.0, move || {
            with(|ui| {
                if ui.clock_id == id {
                    ui.tick(id);
                }
            });
        });
    }

    fn point(&self) -> CGPoint {
        let mouse = NSEvent::mouseLocation();
        CGPoint::new(mouse.x - self.top.x, mouse.y - self.top.y)
    }

    fn hit(&self) -> Option<&Hit> {
        let point = self.point();
        self.scene.hits.iter().rev().find(|hit| contains(hit.area, point))
    }

    pub fn locked(&self) -> bool {
        self.locked
    }

    pub fn inside(&self) -> bool {
        contains(self.sensor.frame(), NSEvent::mouseLocation())
    }

    pub fn mouse_entered(&mut self) {
        if self.hovering || self.dragging_out {
            return;
        }
        self.hovering = true;
        self.hover_id += 1;
        let id = self.hover_id;
        if self.open.is_some() {
            return;
        }
        NSHapticFeedbackManager::defaultPerformer().performFeedbackPattern_performanceTime(
            NSHapticFeedbackPattern::Alignment,
            NSHapticFeedbackPerformanceTime::Now,
        );
        self.update();
        after(0.28, move || {
            with(|ui| {
                if ui.hover_id == id && ui.hovering && ui.open.is_none() && ui.inside() {
                    ui.open(ui.default_tab());
                }
            });
        });
    }

    pub fn mouse_exited(&mut self) {
        if self.inside() {
            return;
        }
        self.leave();
    }

    fn leave(&mut self) {
        self.hovering = false;
        self.dragging = false;
        self.hover_id += 1;
        let id = self.hover_id;
        layers::fade(&self.glow, 0.0, 0.15);
        if self.open.is_none() {
            self.update();
            return;
        }
        after(0.25, move || {
            with(|ui| {
                if ui.hover_id == id && !ui.inside() {
                    ui.open = None;
                    ui.update();
                }
            });
        });
    }

    pub fn mouse_moved(&mut self) {
        if self.open.is_none() {
            return;
        }
        match self.hit().cloned() {
            Some(hit) => {
                let round = !matches!(hit.act, Act::Item(_) | Act::AirDrop | Act::Player | Act::Seek);
                if matches!(hit.act, Act::Seek | Act::Player) {
                    layers::fade(&self.glow, 0.0, 0.1);
                    return;
                }
                let radius = if round { hit.area.size.width / 2.0 } else { 16.0 };
                still(|| {
                    self.glow.setFrame(hit.area);
                    self.glow.setCornerRadius(radius);
                });
                if self.glow.opacity() == 0.0 {
                    layers::fade(&self.glow, 1.0, 0.12);
                }
            }
            None if self.glow.opacity() > 0.0 => layers::fade(&self.glow, 0.0, 0.15),
            None => {}
        }
    }

    pub fn pressed_item(&self) -> Option<(Retained<NSURL>, Retained<NSImage>)> {
        match self.hit()?.act {
            Act::Item(index) => {
                let item = self.shelf.items.get(index)?;
                Some((item.url.clone(), item.icon.clone()))
            }
            _ => None,
        }
    }

    pub fn drag_out(&mut self, active: bool) {
        self.dragging_out = active;
        if !active && !self.inside() {
            self.leave();
        }
    }

    pub fn click(&mut self) -> Option<Act> {
        let hit = self.hit()?.clone();
        if self.open.is_some() {
            layers::spring_number(&self.glow, "transform.scale", -0.18, OPEN);
        }
        self.perform(hit.act)
    }

    pub fn perform(&mut self, act: Act) -> Option<Act> {
        match act {
            Act::Open(tab) => self.open(tab),
            Act::Command(command) => {
                if let Some(player) = &mut self.player {
                    player.send(command);
                }
            }
            Act::Seek => {
                let area = self.scene.hits.iter().find(|hit| hit.act == Act::Seek)?.area;
                let share = ((self.point().x - area.origin.x) / area.size.width).clamp(0.0, 1.0);
                let media = self.media.as_mut()?;
                media.elapsed = share * media.duration;
                media.timestamp = now();
                let seconds = media.elapsed;
                self.player.as_mut()?.seek(seconds);
                self.update();
            }
            Act::Mute => {
                system::toggle_mute();
                self.update();
            }
            _ if self.locked => {}
            Act::Player => {
                let bundle = NSString::from_str(&self.media.as_ref()?.app);
                let workspace = NSWorkspace::sharedWorkspace();
                let url = workspace.URLForApplicationWithBundleIdentifier(&bundle)?;
                workspace.openApplicationAtURL_configuration_completionHandler(&url, &NSWorkspaceOpenConfiguration::configuration(), None);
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
                self.shelf.clear();
                self.scroll_by(0.0);
            }
            Act::AirDrop => {
                let urls: Vec<_> = self.shelf.items.iter().map(|item| item.url.clone()).collect();
                airdrop(&urls);
            }
            Act::Menu => return Some(Act::Menu),
        }
        None
    }

    fn open(&mut self, tab: Tab) {
        let tab = if self.locked { Tab::Music } else { tab };
        if self.open == Some(tab) {
            return;
        }
        if tab == Tab::Shelf {
            self.shelf.reload();
            self.scroll = 0.0;
            self.request_previews();
        }
        self.open = Some(tab);
        self.update();
    }

    fn request_previews(&mut self) {
        for item in &mut self.shelf.items {
            if std::mem::replace(&mut item.previewed, true) {
                continue;
            }
            let path = item.path.clone();
            let done = RcBlock::new(move |preview: *mut QLThumbnailRepresentation, _: *mut objc2_foundation::NSError| {
                let Some(preview) = (unsafe { preview.as_ref() }) else {
                    return;
                };
                let image = Picture(unsafe { preview.NSImage() });
                let path = path.clone();
                crate::post(move |ui| {
                    let image = image;
                    if let Some(item) = ui.shelf.items.iter_mut().find(|item| item.path == path) {
                        item.icon = image.0;
                    }
                    if ui.open == Some(Tab::Shelf) {
                        ui.update();
                    }
                });
            });
            unsafe {
                let request = QLThumbnailGenerationRequest::initWithFileAtURL_size_scale_representationTypes(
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
        let limit = (self.shelf.items.len() as f64 * TILE - SHELF_WIDTH).max(0.0);
        self.scroll = (self.scroll + delta).clamp(0.0, limit);
        self.update();
    }

    pub fn scroll(&mut self, dx: f64, dy: f64, began: bool, ended: bool) {
        if self.open == Some(Tab::Shelf) {
            let delta = if dx.abs() > dy.abs() { dx } else { dy };
            if delta != 0.0 && !self.shelf.items.is_empty() {
                self.scroll_by(-delta);
            }
            return;
        }
        if began {
            self.swipe = Some(0.0);
        }
        if let Some(total) = &mut self.swipe {
            *total += dx;
            let total = *total;
            if total.abs() > 45.0 && self.media.is_some() {
                self.swipe = None;
                let command = if total < 0.0 { media::NEXT } else { media::PREVIOUS };
                layers::spring_number(&self.scene.content, "transform.translation.x", total.signum() * 14.0, OPEN);
                self.perform(Act::Command(command));
            }
        }
        if ended {
            self.swipe = None;
        }
    }

    pub fn drag_entered(&mut self) -> bool {
        if self.locked || self.dragging_out {
            return false;
        }
        self.dragging = true;
        self.hovering = true;
        self.hover_id += 1;
        if self.open == Some(Tab::Shelf) {
            self.update();
        } else {
            self.open(Tab::Shelf);
        }
        true
    }

    pub fn drag_left(&mut self) {
        self.leave();
    }

    pub fn dropping_on_airdrop(&self) -> bool {
        contains(self.airdrop_area(), self.point())
    }

    pub fn dropped(&mut self, urls: &[Retained<NSURL>]) {
        self.dragging = false;
        for url in urls {
            self.shelf.add(url);
        }
        self.request_previews();
        self.update();
        if !self.inside() {
            self.leave();
        }
    }

    pub fn demo(&mut self, step: u32) {
        let sample = |plugged, charging, percent| Power { percent, plugged, charging };
        let real = self.power;
        match step {
            0 => {
                self.power = sample(true, true, 64.0);
                self.notify(self.power_notice());
                self.power = real;
            }
            1 => self.event(Event::LowPower(true)),
            2 => {
                let name = t("Nie przeszkadzać", "Do Not Disturb").into();
                self.focus = None;
                self.event(Event::Focus(Some(Focus { name, symbol: "moon.fill".into() })));
                self.focus = None;
            }
            3 => self.event(Event::Headphones("AirPods Pro".into())),
            4 => self.event(Event::Call(Some(Call { pid: std::process::id() as i32, name: "Demo".into() }))),
            5 => self.open(Tab::Call),
            6 => self.open(Tab::Music),
            7 => self.open(Tab::Shelf),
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

#[cfg(feature = "e2e")]
impl Island {
    pub fn center(&self, act: Act) -> Option<CGPoint> {
        let area = self.scene.hits.iter().find(|hit| hit.act == act)?.area;
        Some(CGPoint::new(
            self.top.x + area.origin.x + area.size.width / 2.0,
            self.top.y + area.origin.y + area.size.height / 2.0,
        ))
    }

    pub fn surface(&self) -> (Retained<Sensor>, isize) {
        (self.view.clone(), self.sensor.windowNumber())
    }

    pub fn opened(&self) -> Option<Tab> {
        self.open
    }

    pub fn files(&self) -> Vec<std::path::PathBuf> {
        self.shelf.items.iter().map(|item| item.path.clone()).collect()
    }

    pub fn away(&self) -> CGPoint {
        CGPoint::new(self.top.x, self.top.y - 500.0)
    }

    pub fn notch_center(&self) -> CGPoint {
        CGPoint::new(self.top.x + 20.0, self.top.y - self.notch.height / 2.0)
    }

    pub fn media(&self) -> Option<&Media> {
        self.media.as_ref()
    }
}

struct Picture(Retained<NSImage>);
unsafe impl Send for Picture {}

fn state(on: bool) -> String {
    if on { t("Włączone", "On") } else { t("Wyłączone", "Off") }.into()
}

fn contains(area: CGRect, point: CGPoint) -> bool {
    (area.origin.x..=area.origin.x + area.size.width).contains(&point.x)
        && (area.origin.y..=area.origin.y + area.size.height).contains(&point.y)
}

pub fn airdrop(urls: &[Retained<NSURL>]) {
    if urls.is_empty() {
        return;
    }
    let urls: Vec<_> = urls.iter().map(|url| Retained::into_super(url.retain())).collect();
    if let Some(service) = NSSharingService::sharingServiceNamed(unsafe { NSSharingServiceNameSendViaAirDrop }) {
        unsafe { service.performWithItems(&NSArray::from_retained_slice(&urls).cast_unchecked()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_grows_an_hour_field() {
        assert_eq!(clock(-4.0), "0:00");
        assert_eq!(clock(65.9), "1:05");
        assert_eq!(clock(3661.0), "1:01:01");
    }

    #[test]
    fn hit_areas_hang_from_the_top_edge() {
        let area = rect(-10.0, 0.0, 20.0, 5.0);
        assert!(contains(area, CGPoint::new(0.0, 0.0)));
        assert!(contains(area, CGPoint::new(10.0, -5.0)));
        assert!(!contains(area, CGPoint::new(0.0, 1.0)));
    }
}
