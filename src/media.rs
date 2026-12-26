use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::AnyThread;
use objc2_app_kit::{NSBitmapImageRep, NSImage};
use objc2_foundation::{
    NSData, NSDataBase64DecodingOptions, NSDictionary, NSJSONReadingOptions, NSJSONSerialization,
    NSNumber, NSString,
};

use crate::layers::{self, Rgb, WHITE};

const LOADER: &str = r#"my $lib = DynaLoader::dl_load_file($ARGV[0], 0) or die DynaLoader::dl_error();
my $run = DynaLoader::dl_find_symbol($lib, "skerry_run") or die DynaLoader::dl_error();
DynaLoader::dl_install_xsub("main::run", $run);
run();"#;

pub const TOGGLE: i32 = 2;
pub const NEXT: i32 = 4;
pub const PREVIOUS: i32 = 5;

#[derive(Default, Clone)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub duration: f64,
    pub elapsed: f64,
    pub timestamp: f64,
    pub playing: bool,
    pub artwork: Option<Retained<NSImage>>,
    pub tint: Rgb,
}

impl Media {
    pub fn position(&self) -> f64 {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |time| time.as_secs_f64());
        let moved = if self.playing && self.timestamp > 0.0 {
            (now - self.timestamp).max(0.0)
        } else {
            0.0
        };
        (self.elapsed + moved).clamp(0.0, self.duration.max(0.0))
    }

    pub fn parse(line: &str, previous: Option<&Media>) -> Option<Media> {
        let data = NSData::with_bytes(line.as_bytes());
        let object = NSJSONSerialization::JSONObjectWithData_options_error(&data, NSJSONReadingOptions(0))
        .ok()?;
        let fields = object.downcast::<NSDictionary>().ok()?;
        let get = |key: &str| -> Option<Retained<AnyObject>> {
            fields.objectForKey(&NSString::from_str(key))
        };
        let text = |key| {
            get(key)
                .and_then(|value| value.downcast::<NSString>().ok())
                .map(|value| value.to_string())
        };
        let number = |key| {
            get(key)
                .and_then(|value| value.downcast::<NSNumber>().ok())
                .map_or(0.0, |value| value.as_f64())
        };
        let title = text("title").filter(|title| !title.is_empty())?;
        let (artwork, tint) = match text("artwork") {
            Some(encoded) => {
                let artwork = NSData::initWithBase64EncodedString_options(
                    NSData::alloc(),
                    &NSString::from_str(&encoded),
                    NSDataBase64DecodingOptions(0),
                )
                .and_then(|data| layers::picture(&data));
                let tint = artwork.as_deref().and_then(accent).unwrap_or(WHITE);
                (artwork, tint)
            }
            None => previous.map_or((None, WHITE), |media| (media.artwork.clone(), media.tint)),
        };
        Some(Media {
            title,
            artist: text("artist").unwrap_or_default(),
            app: text("app").unwrap_or_default(),
            duration: number("duration"),
            elapsed: number("elapsed"),
            timestamp: number("timestamp"),
            playing: number("rate") > 0.0,
            artwork,
            tint,
        })
    }
}

fn accent(image: &NSImage) -> Option<Rgb> {
    let data = image.TIFFRepresentation()?;
    let bitmap = NSBitmapImageRep::imageRepWithData(&data)?;
    let (width, height) = (bitmap.pixelsWide(), bitmap.pixelsHigh());
    let mut sum = [0.0; 4];
    for row in 0..12 {
        for column in 0..12 {
            let pixel = bitmap.colorAtX_y(width * (2 * column + 1) / 24, height * (2 * row + 1) / 24)?;
            let rgb = [pixel.redComponent(), pixel.greenComponent(), pixel.blueComponent()];
            let high = rgb.iter().copied().fold(0.0, f64::max);
            let low = rgb.iter().copied().fold(1.0, f64::min);
            let weight = (high - low).powi(2) + 0.0005;
            for (total, channel) in sum.iter_mut().zip(rgb) {
                *total += channel * weight;
            }
            sum[3] += weight;
        }
    }
    let rgb = [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3]];
    let high = rgb.iter().copied().fold(0.05, f64::max);
    let lift = (0.95 / high).max(1.0);
    Some((
        (rgb[0] * lift).clamp(0.2, 1.0),
        (rgb[1] * lift).clamp(0.2, 1.0),
        (rgb[2] * lift).clamp(0.2, 1.0),
    ))
}

pub struct Player {
    child: Child,
    input: ChildStdin,
}

impl Player {
    pub fn start(on_line: impl Fn(String) + Send + 'static, on_end: impl FnOnce() + Send + 'static) -> Option<Player> {
        let mut child = Command::new("/usr/bin/perl")
            .args(["-MDynaLoader", "-e", LOADER])
            .arg(library()?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        let input = child.stdin.take()?;
        let output = child.stdout.take()?;
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                autoreleasepool(|_| on_line(line));
            }
            std::thread::sleep(Duration::from_secs(5));
            on_end();
        });
        Some(Player { child, input })
    }

    pub fn send(&mut self, command: i32) {
        let _ = writeln!(self.input, "send {command}");
    }

    pub fn seek(&mut self, seconds: f64) {
        let _ = writeln!(self.input, "seek {seconds}");
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn library() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.canonicalize().ok()?.parent()?.to_path_buf();
    [
        folder.join("../Frameworks/libskerry_media.dylib"),
        folder.join("libskerry_media.dylib"),
    ]
    .into_iter()
    .find_map(|path| path.canonicalize().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_artwork_until_helper_sends_a_new_one() {
        let mut first = Media::parse(r#"{"title":"A","rate":1,"duration":200,"elapsed":10}"#, None).unwrap();
        first.tint = (0.1, 0.2, 0.3);
        assert!(first.playing);
        let same = Media::parse(r#"{"title":"A","rate":0}"#, Some(&first)).unwrap();
        assert_eq!(same.tint, first.tint);
        let other = Media::parse(r#"{"title":"B","artwork":""}"#, Some(&first)).unwrap();
        assert_eq!(other.tint, WHITE);
    }

    #[test]
    fn nothing_playing_is_none() {
        assert!(Media::parse("{}", None).is_none());
        assert!(Media::parse("not json", None).is_none());
    }

    #[test]
    fn position_stays_inside_the_track() {
        let media = Media { playing: true, timestamp: 1.0, elapsed: 5.0, duration: 100.0, ..Default::default() };
        assert_eq!(media.position(), 100.0);
        let paused = Media { playing: false, ..media };
        assert_eq!(paused.position(), 5.0);
    }
}
