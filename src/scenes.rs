use std::ops::Deref;

use objc2::rc::Retained;
use objc2_app_kit::NSRunningApplication;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_quartz_core::{CALayer, CATextLayer, CATransform3D};

use crate::calendar::{self, Access};
use crate::island::{Island, Tab, Value, now};
use crate::layers::{
    self, Align, BLACK, BLUE, GRAY, GREEN, ORANGE, RED, Rgb, Type, WHITE, Weight, YELLOW, rect,
};
use crate::media::{self, Media};
use crate::settings::{self, Key};
use crate::surface::Place;
use crate::system::{self, Power};
use crate::{lyrics, t};

pub const WIDTH: f64 = 440.0;
const HALF: f64 = WIDTH / 2.0;
const HEIGHT: f64 = 122.0;
const PANEL: f64 = 96.0;
const EDGE: f64 = 18.0;
pub const TILE: f64 = 76.0;
const SHELF_LEFT: f64 = -HALF + EDGE + 100.0;
pub const SHELF_WIDTH: f64 = HALF - EDGE - SHELF_LEFT;
pub const ROW: f64 = 24.0;
pub const PRESETS: [u32; 6] = [1, 5, 10, 15, 25, 45];

const TITLE: Type = Type {
    size: 15.0,
    weight: Weight::Semibold,
    tint: WHITE,
};
const BODY: Type = Type {
    size: 13.0,
    weight: Weight::Regular,
    tint: GRAY,
};
const WING: Type = Type {
    size: 13.0,
    weight: Weight::Medium,
    tint: WHITE,
};
const SMALL: Type = Type {
    size: 10.5,
    weight: Weight::Medium,
    tint: GRAY,
};
const CODE: Type = Type {
    size: 11.0,
    weight: Weight::Code,
    tint: WHITE,
};
const HUGE: Type = Type {
    size: 40.0,
    weight: Weight::Medium,
    tint: WHITE,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Idle,
    Music,
    Call,
    Timer,
    Notice(u32),
    Open(Tab),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Open(Tab),
    Command(i32),
    Shuffle,
    Repeat,
    Seek,
    Player,
    Mute,
    CallApp,
    Item(usize),
    Remove(usize),
    AirDrop,
    Clear,
    Clip(usize),
    Minutes(u32),
    TimerStart,
    TimerPause,
    TimerStop,
    CalendarAccess,
    Join(usize),
    Claude(Option<bool>),
    Download,
    Menu,
}

impl Act {
    pub fn label(self) -> String {
        match self {
            Act::Open(Tab::Music) => t("Muzyka", "Music").into(),
            Act::Open(Tab::Shelf) => t("Schowek na pliki", "File shelf").into(),
            Act::Open(Tab::Timer) => t("Minutnik", "Timer").into(),
            Act::Open(Tab::Calendar) => t("Kalendarz", "Calendar").into(),
            Act::Open(Tab::Clips) => t("Historia kopiowania", "Clipboard history").into(),
            Act::Open(Tab::Call) => t("Rozmowa", "Call").into(),
            Act::Open(Tab::Claude) => "Claude Code".into(),
            Act::Command(media::PREVIOUS) => t("Poprzedni", "Previous").into(),
            Act::Command(media::NEXT) => t("Następny", "Next").into(),
            Act::Shuffle => t("Losowo", "Shuffle").into(),
            Act::Repeat => t("Powtarzaj", "Repeat").into(),
            Act::Command(media::LIKE) => t("Lubię to", "Like").into(),
            Act::Command(_) => t("Odtwórz lub wstrzymaj", "Play or pause").into(),
            Act::Seek => t("Przewiń", "Seek").into(),
            Act::Player => t("Otwórz odtwarzacz", "Open the player").into(),
            Act::Mute => t("Wycisz lub włącz mikrofon", "Mute or unmute the microphone").into(),
            Act::CallApp => t("Otwórz aplikację", "Open the app").into(),
            Act::AirDrop => t(
                "Wyślij wszystko przez AirDrop",
                "Send everything with AirDrop",
            )
            .into(),
            Act::Clear => t("Wyczyść", "Clear").into(),
            Act::Minutes(minutes) => format!("{minutes} min"),
            Act::TimerStart => t("Uruchom minutnik", "Start the timer").into(),
            Act::TimerPause => {
                t("Wstrzymaj lub wznów minutnik", "Pause or resume the timer").into()
            }
            Act::TimerStop => t("Anuluj minutnik", "Cancel the timer").into(),
            Act::CalendarAccess => t("Połącz kalendarz", "Connect the calendar").into(),
            Act::Join(_) => t("Dołącz", "Join").into(),
            Act::Claude(Some(true)) => t("Zezwól", "Allow").into(),
            Act::Claude(Some(false)) => t("Odrzuć", "Deny").into(),
            Act::Claude(None) => t("W terminalu", "In the terminal").into(),
            Act::Download => t("Pobierz aktualizację", "Download the update").into(),
            Act::Menu => t("Ustawienia", "Settings").into(),
            Act::Item(_) | Act::Remove(_) | Act::Clip(_) => String::new(),
        }
    }
}

#[derive(Clone)]
pub struct Hit {
    pub area: CGRect,
    pub act: Act,
    pub label: String,
}

pub type Clock = (Retained<CATextLayer>, Box<dyn Fn() -> String>);

pub struct Scene {
    pub kind: Kind,
    pub size: CGSize,
    pub radius: f64,
    pub content: Retained<CALayer>,
    pub body: Retained<CALayer>,
    pub marker: Option<Retained<CALayer>>,
    pub hits: Vec<Hit>,
    pub clock: Option<Clock>,
    pub bubble: Option<(Retained<CALayer>, Act)>,
}

impl Scene {
    pub fn new(kind: Kind, size: CGSize, radius: f64) -> Scene {
        let content = CALayer::new();
        Scene {
            kind,
            size,
            radius,
            body: content.clone(),
            content,
            marker: None,
            hits: Vec::new(),
            clock: None,
            bubble: None,
        }
    }

    fn add(&self, layer: &CALayer) {
        self.body.addSublayer(layer);
    }

    fn text(&self, value: &str, style: Type, frame: CGRect, align: Align) {
        self.add(&layers::text(value, style, frame, align));
    }

    fn hit(&mut self, area: CGRect, act: Act) {
        self.hits.push(Hit {
            area,
            act,
            label: act.label(),
        });
    }

    fn icon(
        &mut self,
        symbol: &str,
        points: f64,
        tint: Rgb,
        center: (f64, f64),
        reach: f64,
        act: Act,
    ) {
        self.add(&layers::symbol(symbol, points, tint, center));
        self.hit(
            rect(center.0 - reach, center.1 - reach, 2.0 * reach, 2.0 * reach),
            act,
        );
    }

    fn round(
        &mut self,
        symbol: &str,
        tint: Rgb,
        alpha: f64,
        center: (f64, f64),
        reach: f64,
        act: Act,
    ) {
        self.add(&layers::fill(
            rect(center.0 - reach, center.1 - reach, 2.0 * reach, 2.0 * reach),
            tint,
            alpha,
            reach,
        ));
        self.icon(symbol, reach * 0.8, WHITE, center, reach, act);
    }

    fn pill(&mut self, label: &str, tint: Rgb, alpha: f64, frame: CGRect, act: Act) {
        self.add(&layers::fill(frame, tint, alpha, frame.size.height / 2.0));
        let y = -(frame.origin.y + frame.size.height / 2.0) - 8.0;
        self.text(
            label,
            WING,
            rect(frame.origin.x, y, frame.size.width, 17.0),
            Align::Center,
        );
        self.hit(frame, act);
    }

    fn message(&self, symbol: &str, message: &str, top: f64) {
        self.add(&layers::symbol(symbol, 26.0, GRAY, (0.0, top + 34.0)));
        self.text(
            message,
            BODY,
            rect(-HALF, top + 60.0, WIDTH, 18.0),
            Align::Center,
        );
    }

    fn scale(&mut self, scale: f64) {
        self.size = CGSize::new(self.size.width * scale, self.size.height * scale);
        self.radius *= scale;
        let grown = CALayer::new();
        self.content
            .setTransform(CATransform3D::new_scale(scale, scale, 1.0));
        grown.addSublayer(&self.content);
        self.content = grown;
        for hit in &mut self.hits {
            let CGRect { origin, size } = hit.area;
            hit.area = CGRect::new(
                CGPoint::new(origin.x * scale, origin.y * scale),
                CGSize::new(size.width * scale, size.height * scale),
            );
        }
    }
}

pub fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub struct Painter<'a> {
    pub ui: &'a Island,
    pub place: Place,
    pub open: Option<Tab>,
}

impl Deref for Painter<'_> {
    type Target = Island;

    fn deref(&self) -> &Island {
        self.ui
    }
}

impl Painter<'_> {
    pub fn paint(&self) -> Scene {
        if let Some(tab) = self.open {
            return self.paint_open(tab);
        }
        if self.notice.is_some() {
            return self.paint_notice();
        }
        let running = self.activities();
        let mut scene = match running.first() {
            Some(Tab::Call) => self.paint_wings(Kind::Call),
            Some(Tab::Timer) => self.paint_wings(Kind::Timer),
            Some(_) => self.paint_wings(Kind::Music),
            None => {
                let height = if self.place.real {
                    self.place.notch.height
                } else {
                    4.0
                };
                let size = CGSize::new(self.place.notch.width, height);
                Scene::new(Kind::Idle, size, if self.place.real { 9.0 } else { 2.0 })
            }
        };
        if let Some(&second) = running.get(1) {
            scene.bubble = Some((self.bubble(second), Act::Open(second)));
        }
        let whole = rect(
            -scene.size.width / 2.0,
            0.0,
            scene.size.width,
            scene.size.height,
        );
        scene.hit(whole, Act::Open(self.default_tab()));
        scene
    }

    fn middle(&self) -> f64 {
        self.place.notch.height / 2.0
    }

    fn top(&self) -> f64 {
        self.place.notch.height + 8.0
    }

    fn paint_wings(&self, kind: Kind) -> Scene {
        let notch = self.place.notch;
        let side = if kind == Kind::Music {
            notch.height + 8.0
        } else {
            62.0
        };
        let mut scene = Scene::new(
            kind,
            CGSize::new(notch.width + 2.0 * side, notch.height),
            11.0,
        );
        let wing = notch.width / 2.0 + side / 2.0 - 1.0;
        let middle = self.middle();
        let mut label = |tint: Rgb, value: Box<dyn Fn() -> String>| {
            let frame = rect(wing - side / 2.0, middle - 8.0, side, 17.0);
            let layer = layers::text(&value(), Type { tint, ..WING }, frame, Align::Center);
            scene.add(&layer);
            scene.clock = Some((layer, value));
        };
        match kind {
            Kind::Call => {
                let since = self.call.as_ref().map_or_else(now, |(_, since)| *since);
                label(GREEN, Box::new(move || clock(now() - since)));
                scene.add(&layers::symbol("phone.fill", 14.0, GREEN, (-wing, middle)));
            }
            Kind::Timer => {
                if let Some(timer) = self.timer {
                    label(ORANGE, Box::new(move || clock(timer.left().ceil())));
                    let symbol = if timer.paused.is_some() {
                        "pause.fill"
                    } else {
                        "timer"
                    };
                    scene.add(&layers::symbol(symbol, 14.0, ORANGE, (-wing, middle)));
                }
            }
            _ => {
                if let Some(media) = &self.media {
                    let art = notch.height - 10.0;
                    self.artwork(
                        &scene.content,
                        media,
                        rect(-wing - art / 2.0, middle - art / 2.0, art, art),
                        6.0,
                    );
                    scene.add(&layers::equalizer(
                        (wing, middle),
                        art * 0.7,
                        media.tint,
                        media.playing,
                    ));
                }
            }
        }
        scene
    }

    fn bubble(&self, tab: Tab) -> Retained<CALayer> {
        let holder = CALayer::new();
        let size = self.place.notch.height - 10.0;
        match (&self.media, tab) {
            (Some(media), Tab::Music) => {
                self.artwork(
                    &holder,
                    media,
                    rect(-size / 2.0, -size / 2.0, size, size),
                    size / 2.0,
                );
            }
            _ => holder.addSublayer(&layers::symbol("timer", 14.0, ORANGE, (0.0, 0.0))),
        }
        holder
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
            parent.addSublayer(&layers::symbol(
                "music.note",
                frame.size.width * 0.42,
                GRAY,
                center,
            ));
        }
    }

    fn paint_notice(&self) -> Scene {
        let notch = self.place.notch;
        let mut scene = Scene::new(Kind::Notice(self.notice_id), notch, 11.0);
        let Some(notice) = &self.notice else {
            return scene;
        };
        let middle = self.middle();
        let percent = |value: f64| format!("{}%", value.round());
        let title = if notice.title.is_empty() {
            0.0
        } else {
            layers::measure(&notice.title, WING).min(190.0) + 8.0
        };
        let left = 40.0 + title;
        let right = match &notice.value {
            Value::None => 0.0,
            Value::Text(text, _) => layers::measure(text, WING) + 24.0,
            Value::Battery(value, _) => layers::measure(&percent(*value), WING) + 60.0,
            Value::Level(_) => 118.0,
        };
        let side = left.max(right);
        let edge = notch.width / 2.0 + side;
        scene.size.width = 2.0 * edge;
        scene.add(&layers::symbol(
            &notice.symbol,
            14.0,
            notice.tint,
            (-edge + 23.0, middle),
        ));
        if title > 0.0 {
            scene.text(
                &notice.title,
                WING,
                rect(-edge + 38.0, middle - 8.0, title, 17.0),
                Align::Left,
            );
        }
        match &notice.value {
            Value::None => {}
            Value::Text(text, tint) => {
                scene.text(
                    text,
                    Type {
                        tint: *tint,
                        ..WING
                    },
                    rect(edge - side, middle - 8.0, side - 14.0, 17.0),
                    Align::Right,
                );
            }
            Value::Battery(value, tint) => {
                let frame = rect(edge - side, middle - 8.0, side - 46.0, 17.0);
                scene.text(
                    &percent(*value),
                    Type {
                        tint: *tint,
                        ..WING
                    },
                    frame,
                    Align::Right,
                );
                scene.add(&layers::battery((edge - 26.0, middle), *value, *tint, true));
            }
            Value::Level(level) => {
                scene.add(&layers::bar(
                    rect(edge - 114.0, middle - 3.0, 98.0, 6.0),
                    *level,
                    WHITE,
                ));
            }
        }
        let whole = rect(-edge, 0.0, 2.0 * edge, notch.height);
        scene.hit(whole, notice.act.unwrap_or(Act::Open(self.default_tab())));
        scene
    }

    fn paint_open(&self, tab: Tab) -> Scene {
        let mut scene = Scene::new(
            Kind::Open(tab),
            CGSize::new(WIDTH, self.place.notch.height + HEIGHT),
            30.0,
        );
        if !self.locked {
            self.paint_header(&mut scene, tab);
        }
        scene.body = CALayer::new();
        scene.content.addSublayer(&scene.body);
        match tab {
            Tab::Music => self.paint_music(&mut scene),
            Tab::Shelf => self.paint_shelf(&mut scene),
            Tab::Timer => self.paint_timer(&mut scene),
            Tab::Calendar => self.paint_calendar(&mut scene),
            Tab::Clips => self.paint_clips(&mut scene),
            Tab::Call => self.paint_call(&mut scene),
            Tab::Claude => self.paint_claude(&mut scene),
        }
        let scale = settings::scale();
        if scale > 1.0 {
            scene.scale(scale);
        }
        scene
    }

    fn paint_header(&self, scene: &mut Scene, selected: Tab) {
        let middle = self.middle();
        let tint = |tab: Tab| if tab == selected { WHITE } else { GRAY };
        let mut tabs = vec![
            (Tab::Music, "music.note"),
            (Tab::Shelf, "tray.full.fill"),
            (Tab::Timer, "timer"),
            (Tab::Calendar, "calendar"),
        ];
        if settings::on(Key::Clips) {
            tabs.push((Tab::Clips, "doc.on.clipboard.fill"));
        }
        let free = HALF - self.place.notch.width / 2.0;
        let step = ((free - 39.0) / (tabs.len() - 1) as f64).min(25.5);
        let mut icons: Vec<_> = tabs
            .into_iter()
            .enumerate()
            .map(|(index, (tab, symbol))| {
                (
                    -HALF + 25.0 + step * index as f64,
                    symbol,
                    tint(tab),
                    Act::Open(tab),
                )
            })
            .collect();

        let filled = match selected {
            Tab::Shelf => !self.shelf.items.is_empty(),
            Tab::Clips => !self.clips.is_empty(),
            _ => false,
        };
        let extra: Vec<_> = [
            (
                self.call.is_some(),
                "phone.fill",
                tint(Tab::Call),
                Act::Open(Tab::Call),
            ),
            (
                !self.requests.is_empty(),
                "sparkles",
                tint(Tab::Claude),
                Act::Open(Tab::Claude),
            ),
            (filled, "trash.fill", GRAY, Act::Clear),
        ]
        .into_iter()
        .filter(|(shown, ..)| *shown)
        .collect();
        icons.push((HALF - 26.0, "gearshape.fill", GRAY, Act::Menu));
        let mut x = HALF - 39.0;
        let room = free - 41.0 - 25.0 * extra.len() as f64;
        if self.update.is_some() && room >= 60.0 {
            let frame = rect(x - 58.0, middle - 10.0, 58.0, 20.0);
            scene.pill(t("Pobierz", "Download"), BLUE, 1.0, frame, Act::Download);
            x -= 60.0;
        } else if room >= 31.0 {
            let tint = match self.power {
                Power { plugged: true, .. } => GREEN,
                Power { percent, .. } if percent <= 20.0 => RED,
                _ if system::low_power() => YELLOW,
                _ => WHITE,
            };
            scene.add(&layers::battery(
                (x - 17.0, middle),
                self.power.percent,
                tint,
                false,
            ));
            x -= 31.0;
        }
        for (_, symbol, tint, act) in extra {
            icons.push((x - 12.5, symbol, tint, act));
            x -= 25.0;
        }
        for (x, symbol, tint, act) in icons {
            if act == Act::Open(selected) {
                let marker =
                    layers::fill(rect(x - 12.0, middle - 11.0, 24.0, 22.0), WHITE, 0.18, 9.0);
                scene.add(&marker);
                scene.marker = Some(marker);
            }
            scene.icon(symbol, 11.5, tint, (x, middle), 12.0, act);
        }
    }

    fn paint_music(&self, scene: &mut Scene) {
        let top = self.top();
        let Some(media) = &self.media else {
            return scene.message(
                "music.note",
                t("Nic teraz nie gra", "Nothing is playing"),
                top,
            );
        };
        let frame = rect(-HALF + EDGE, top, PANEL, PANEL);
        self.artwork(&scene.body, media, frame, 14.0);
        if !self.locked {
            scene.hit(frame, Act::Player);
        }
        let left = -HALF + 130.0;
        let right = HALF - 22.0;
        let mut edge = right - 34.0;
        if let Some(liked) = media.liked {
            let (symbol, tint) = if liked {
                ("heart.fill", RED)
            } else {
                ("heart", GRAY)
            };
            scene.icon(
                symbol,
                14.0,
                tint,
                (edge - 8.0, top + 18.0),
                14.0,
                Act::Command(media::LIKE),
            );
            edge -= 30.0;
        }
        scene.text(
            &media.title,
            TITLE,
            rect(left, top + 1.0, edge - left, 20.0),
            Align::Left,
        );
        scene.text(
            &media.artist,
            BODY,
            rect(left, top + 20.0, edge - left, 18.0),
            Align::Left,
        );
        scene.add(&layers::equalizer(
            (right - 10.0, top + 18.0),
            20.0,
            media.tint,
            media.playing,
        ));

        if (1.0..86_400.0).contains(&media.duration) {
            let position = media.position();
            let bar = rect(left + 38.0, top + 49.0, right - left - 76.0, 5.0);
            let level = layers::bar(bar, position / media.duration, WHITE);
            if media.playing {
                layers::fill_up(&level, media.duration - position);
            }
            scene.add(&level);
            let label = |x: f64, value: f64, align| {
                layers::text(&clock(value), SMALL, rect(x, top + 44.5, 34.0, 14.0), align)
            };
            let elapsed = label(left, position, Align::Left);
            scene.add(&elapsed);
            scene.add(&label(right - 34.0, media.duration, Align::Right));
            scene.hit(
                rect(left + 38.0, top + 42.0, right - left - 76.0, 19.0),
                Act::Seek,
            );
            if media.playing {
                let (start, from, end) = (now(), position, media.duration);
                scene.clock = Some((
                    elapsed,
                    Box::new(move || clock((from + now() - start).min(end))),
                ));
            }
        }
        let center = (left + right) / 2.0;
        let y = top + 80.0;
        scene.icon(
            "backward.fill",
            17.0,
            WHITE,
            (center - 58.0, y),
            17.0,
            Act::Command(media::PREVIOUS),
        );
        let symbol = if media.playing {
            "pause.fill"
        } else {
            "play.fill"
        };
        scene.icon(
            symbol,
            24.0,
            WHITE,
            (center, y),
            19.0,
            Act::Command(media::TOGGLE),
        );
        scene.icon(
            "forward.fill",
            17.0,
            WHITE,
            (center + 58.0, y),
            17.0,
            Act::Command(media::NEXT),
        );
        if let Some(mode) = media.shuffle {
            let tint = if mode > 1 { media.tint } else { GRAY };
            scene.icon(
                "shuffle",
                13.0,
                tint,
                (center - 108.0, y),
                15.0,
                Act::Shuffle,
            );
        }
        if let Some(mode) = media.repeat {
            let symbol = if mode == media::REPEAT_ONE {
                "repeat.1"
            } else {
                "repeat"
            };
            let tint = if mode > 1 { media.tint } else { GRAY };
            scene.icon(symbol, 13.0, tint, (center + 108.0, y), 15.0, Act::Repeat);
        }
        if let Some(lines) = self.lines() {
            let (line, next) = lyrics::around(lines, media.position());
            let y = top + PANEL + 10.0;
            let line = line.filter(|line| !line.is_empty()).unwrap_or("♪");
            let line = layers::text(
                line,
                Type {
                    tint: media.tint,
                    ..TITLE
                },
                rect(-HALF + EDGE, y, WIDTH - 2.0 * EDGE, 20.0),
                Align::Center,
            );
            layers::fade_in(&line, 0.0);
            scene.add(&line);
            if let Some((_, next)) = next {
                scene.text(
                    next,
                    BODY,
                    rect(-HALF + EDGE, y + 21.0, WIDTH - 2.0 * EDGE, 18.0),
                    Align::Center,
                );
            }
            scene.size.height += 48.0;
        }
    }

    fn paint_call(&self, scene: &mut Scene) {
        let Some((call, since)) = &self.call else {
            return;
        };
        let top = self.top() + 16.0;
        let frame = rect(-HALF + 24.0, top, 60.0, 60.0);
        match NSRunningApplication::runningApplicationWithProcessIdentifier(call.pid)
            .and_then(|app| app.icon())
        {
            Some(icon) => scene.add(&layers::image(&icon, frame, 0.0)),
            None => {
                scene.add(&layers::fill(frame, GREEN, 1.0, 14.0));
                scene.add(&layers::symbol(
                    "phone.fill",
                    26.0,
                    WHITE,
                    (-HALF + 54.0, top + 30.0),
                ));
            }
        }
        scene.text(
            &call.name,
            TITLE,
            rect(-HALF + 98.0, top + 9.0, 205.0, 20.0),
            Align::Left,
        );
        let since = *since;
        let label = layers::text(
            &clock(now() - since),
            Type {
                tint: GREEN,
                ..BODY
            },
            rect(-HALF + 98.0, top + 30.0, 205.0, 18.0),
            Align::Left,
        );
        scene.add(&label);
        scene.clock = Some((label, Box::new(move || clock(now() - since))));
        if let Some(muted) = system::muted() {
            let (symbol, tint, alpha) = if muted {
                ("mic.slash.fill", RED, 1.0)
            } else {
                ("mic.fill", WHITE, 0.16)
            };
            scene.round(
                symbol,
                tint,
                alpha,
                (HALF - 104.0, top + 30.0),
                23.0,
                Act::Mute,
            );
        }
        scene.round(
            "arrow.up.forward",
            GREEN,
            1.0,
            (HALF - 47.0, top + 30.0),
            23.0,
            Act::CallApp,
        );
    }

    fn paint_timer(&self, scene: &mut Scene) {
        let top = self.top();
        let left = -HALF + EDGE;
        let Some(timer) = self.timer else {
            let minutes = settings::timer_minutes();
            let shift = |by: i64| Act::Minutes((i64::from(minutes) + by).clamp(1, 180) as u32);
            scene.round(
                "minus",
                WHITE,
                0.16,
                (left + 20.0, top + 28.0),
                17.0,
                shift(-1),
            );
            scene.text(
                &clock(f64::from(minutes) * 60.0),
                HUGE,
                rect(left + 44.0, top + 3.0, 170.0, 50.0),
                Align::Center,
            );
            scene.round(
                "plus",
                WHITE,
                0.16,
                (left + 238.0, top + 28.0),
                17.0,
                shift(1),
            );
            scene.pill(
                "Start",
                ORANGE,
                1.0,
                rect(HALF - EDGE - 116.0, top + 9.0, 116.0, 38.0),
                Act::TimerStart,
            );
            let step = (WIDTH - 2.0 * EDGE + 8.0) / PRESETS.len() as f64;
            for (index, preset) in PRESETS.into_iter().enumerate() {
                let alpha = if preset == minutes { 0.3 } else { 0.12 };
                let frame = rect(left + index as f64 * step, top + 64.0, step - 8.0, 30.0);
                scene.pill(
                    &format!("{preset} min"),
                    WHITE,
                    alpha,
                    frame,
                    Act::Minutes(preset),
                );
            }
            return;
        };
        let label = layers::text(
            &clock(timer.left().ceil()),
            Type {
                tint: ORANGE,
                ..HUGE
            },
            rect(left, top + 8.0, 240.0, 50.0),
            Align::Left,
        );
        scene.add(&label);
        scene.clock = Some((label, Box::new(move || clock(timer.left().ceil()))));
        let bar = layers::bar(
            rect(left, top + 76.0, WIDTH - 2.0 * EDGE, 6.0),
            1.0 - timer.left() / timer.total,
            ORANGE,
        );
        if timer.paused.is_none() {
            layers::fill_up(&bar, timer.left());
        }
        scene.add(&bar);
        let symbol = if timer.paused.is_some() {
            "play.fill"
        } else {
            "pause.fill"
        };
        scene.round(
            symbol,
            ORANGE,
            1.0,
            (HALF - 96.0, top + 32.0),
            23.0,
            Act::TimerPause,
        );
        scene.round(
            "xmark",
            WHITE,
            0.16,
            (HALF - 41.0, top + 32.0),
            23.0,
            Act::TimerStop,
        );
    }

    fn paint_calendar(&self, scene: &mut Scene) {
        let top = self.top();
        let access = calendar::access();
        if self.meetings.is_empty() && access != Access::Granted {
            scene.add(&layers::symbol("calendar", 24.0, GRAY, (0.0, top + 26.0)));
            let label = if access == Access::Denied {
                t("Zezwól w Ustawieniach…", "Allow in Settings…")
            } else {
                t("Połącz kalendarz", "Connect the calendar")
            };
            return scene.pill(
                label,
                BLUE,
                1.0,
                rect(-110.0, top + 54.0, 220.0, 32.0),
                Act::CalendarAccess,
            );
        }
        if self.meetings.is_empty() {
            return scene.message(
                "calendar",
                t("Nic w planach do jutra", "Nothing planned until tomorrow"),
                top,
            );
        }
        for (index, meeting) in self.meetings.iter().take(3).enumerate() {
            let y = top + index as f64 * 33.0;
            scene.add(&layers::fill(
                rect(-HALF + EDGE, y + 2.0, 4.0, 26.0),
                meeting.tint,
                1.0,
                2.0,
            ));
            let live = meeting.start <= now();
            let time = if live {
                t("Teraz", "Now").into()
            } else {
                calendar::hour(meeting.start)
            };
            let tint = if live { GREEN } else { GRAY };
            scene.text(
                &time,
                Type { tint, ..WING },
                rect(-HALF + 32.0, y + 6.0, 66.0, 18.0),
                Align::Left,
            );
            let room = if meeting.link.is_some() {
                WIDTH - 218.0
            } else {
                WIDTH - 118.0
            };
            scene.text(
                &meeting.title,
                WING,
                rect(-HALF + 100.0, y + 6.0, room, 18.0),
                Align::Left,
            );
            if meeting.link.is_some() {
                scene.pill(
                    t("Dołącz", "Join"),
                    GREEN,
                    0.9,
                    rect(HALF - EDGE - 90.0, y + 2.0, 90.0, 26.0),
                    Act::Join(index),
                );
            }
        }
    }

    fn paint_clips(&self, scene: &mut Scene) {
        let top = self.top();
        if self.clips.is_empty() {
            return scene.message(
                "doc.on.clipboard",
                t(
                    "Skopiuj coś, a pojawi się tutaj",
                    "Copy something and it shows up here",
                ),
                top,
            );
        }
        let list = layers::fill(
            rect(-HALF + EDGE, top, WIDTH - 2.0 * EDGE, PANEL),
            WHITE,
            0.07,
            14.0,
        );
        list.setMasksToBounds(true);
        scene.add(&list);
        for (index, clip) in self.clips.iter().enumerate() {
            let y = index as f64 * ROW - self.scroll;
            if !(-ROW..PANEL).contains(&y) {
                continue;
            }
            let line: String = clip
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(200)
                .collect();
            let frame = CGRect::new(
                CGPoint::new(12.0, PANEL - y - 20.0),
                CGSize::new(WIDTH - 2.0 * EDGE - 24.0, 17.0),
            );
            list.addSublayer(&layers::text(
                &line,
                Type {
                    tint: WHITE,
                    ..BODY
                },
                frame,
                Align::Left,
            ));
            let (from, to) = (y.max(0.0), (y + ROW).min(PANEL));
            if to - from > 6.0 {
                let area = rect(-HALF + EDGE, top + from, WIDTH - 2.0 * EDGE, to - from);
                scene.hits.push(Hit {
                    area,
                    act: Act::Clip(index),
                    label: format!("{} {line}", t("Kopiuj", "Copy")),
                });
            }
        }
    }

    fn paint_claude(&self, scene: &mut Scene) {
        let Some(request) = self.requests.first() else {
            return;
        };
        let top = self.top();
        scene.size.height += 62.0;
        let more = if self.requests.len() > 1 {
            format!("  +{}", self.requests.len() - 1)
        } else {
            String::new()
        };
        let title = format!("{}: {}{more}", request.project, request.tool);
        scene.text(
            &title,
            TITLE,
            rect(-HALF + EDGE, top, WIDTH - 2.0 * EDGE, 20.0),
            Align::Left,
        );
        scene.add(&layers::fill(
            rect(-HALF + EDGE, top + 26.0, WIDTH - 2.0 * EDGE, 92.0),
            WHITE,
            0.09,
            12.0,
        ));
        match &request.detail {
            Some(lines) => {
                for (index, line) in lines.iter().enumerate() {
                    let y = top + 30.0 + index as f64 * 14.0;
                    scene.text(
                        line,
                        CODE,
                        rect(-HALF + EDGE + 10.0, y, WIDTH - 2.0 * EDGE - 14.0, 14.0),
                        Align::Left,
                    );
                }
            }
            None => scene.text(
                t(
                    "Za długie, żeby pokazać całość. Sprawdź to w terminalu.",
                    "Too long to show in full. Check it in the terminal.",
                ),
                BODY,
                rect(-HALF, top + 63.0, WIDTH, 18.0),
                Align::Center,
            ),
        }
        let choices = [
            (Some(false), RED, 0.85),
            (None, WHITE, 0.16),
            (Some(true), GREEN, 0.9),
        ];
        let shown = if request.detail.is_some() { 3 } else { 2 };
        let step = (WIDTH - 2.0 * EDGE + 8.0) / shown as f64;
        for (index, (answer, tint, alpha)) in choices.into_iter().take(shown).enumerate() {
            let frame = rect(
                -HALF + EDGE + index as f64 * step,
                top + 127.0,
                step - 8.0,
                32.0,
            );
            scene.pill(
                &Act::Claude(answer).label(),
                tint,
                alpha,
                frame,
                Act::Claude(answer),
            );
        }
    }

    pub fn airdrop_area(place: Place) -> CGRect {
        let scale = settings::scale();
        rect(
            (-HALF + EDGE) * scale,
            (place.notch.height + 8.0) * scale,
            90.0 * scale,
            PANEL * scale,
        )
    }

    fn paint_shelf(&self, scene: &mut Scene) {
        let top = self.top();
        let zone = rect(-HALF + EDGE, top, 90.0, PANEL);
        let center = -HALF + EDGE + 45.0;
        scene.add(&layers::dashed(zone, 16.0, BLUE, 0.8));
        scene.add(&layers::symbol(
            "airplay.audio",
            24.0,
            BLUE,
            (center, top + 40.0),
        ));
        scene.text(
            "AirDrop",
            Type {
                tint: BLUE,
                ..SMALL
            },
            rect(zone.origin.x, top + 66.0, 90.0, 14.0),
            Align::Center,
        );
        scene.hit(zone, Act::AirDrop);

        let frame = rect(SHELF_LEFT, top, SHELF_WIDTH, PANEL);
        if self.shelf.items.is_empty() {
            scene.add(&layers::dashed(
                frame,
                16.0,
                WHITE,
                if self.dragging { 0.8 } else { 0.35 },
            ));
            scene.add(&layers::symbol(
                "tray.and.arrow.down.fill",
                22.0,
                GRAY,
                (SHELF_LEFT + SHELF_WIDTH / 2.0, top + 38.0),
            ));
            scene.text(
                t("Upuść tu pliki", "Drop files here"),
                BODY,
                rect(SHELF_LEFT, top + 60.0, SHELF_WIDTH, 18.0),
                Align::Center,
            );
            return;
        }
        let list = layers::fill(frame, WHITE, if self.dragging { 0.16 } else { 0.07 }, 16.0);
        list.setMasksToBounds(true);
        scene.add(&list);
        let visible = |left: f64, right: f64| {
            let (left, right) = (left.max(0.0), right.min(SHELF_WIDTH));
            (right - left > 8.0).then_some((SHELF_LEFT + left, right - left))
        };
        for (index, item) in self.shelf.items.iter().enumerate() {
            let x = index as f64 * TILE - self.scroll;
            if !(-TILE..SHELF_WIDTH).contains(&x) {
                continue;
            }
            let icon = CGRect::new(CGPoint::new(x + 14.0, 35.0), CGSize::new(48.0, 48.0));
            list.addSublayer(&layers::image(&item.icon, icon, 0.0));
            let name = CGRect::new(CGPoint::new(x + 4.0, 13.0), CGSize::new(TILE - 8.0, 14.0));
            list.addSublayer(&layers::text(
                &item.name(),
                Type {
                    tint: WHITE,
                    ..SMALL
                },
                name,
                Align::Center,
            ));
            if let Some((left, width)) = visible(x, x + TILE) {
                scene.hits.push(Hit {
                    area: rect(left, top, width, PANEL),
                    act: Act::Item(index),
                    label: item.name(),
                });
            }
            if let Some((left, width)) = visible(x + 54.0, x + 74.0) {
                let badge = CGRect::new(CGPoint::new(x + 56.0, 72.0), CGSize::new(16.0, 16.0));
                let cover = layers::fill(badge, WHITE, 0.3, 8.0);
                list.addSublayer(&layers::fill(badge, BLACK, 1.0, 8.0));
                list.addSublayer(&cover);
                list.addSublayer(&layers::symbol("xmark", 7.5, WHITE, (x + 64.0, -80.0)));
                scene.hits.push(Hit {
                    area: rect(left, top + 6.0, width, 20.0),
                    act: Act::Remove(index),
                    label: format!(
                        "{} {}",
                        t("Usuń ze schowka", "Remove from the shelf"),
                        item.name()
                    ),
                });
            }
        }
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
}
