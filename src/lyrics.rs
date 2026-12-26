use serde_json::Value;

use crate::{net, post};

const SEARCH: &str = "https://lrclib.net/api/search";
const TOLERANCE: f64 = 3.0;
pub const LONGEST_SONG: f64 = 900.0;

pub type Lines = Vec<(f64, String)>;

fn stamp(tag: &str) -> Option<f64> {
    let (minutes, seconds) = tag.split_once(':')?;
    let seconds = seconds
        .parse::<f64>()
        .ok()
        .filter(|seconds| (0.0..60.0).contains(seconds))?;
    Some(f64::from(minutes.parse::<u16>().ok()?) * 60.0 + seconds)
}

fn synced(text: &str) -> Lines {
    let mut lines = Vec::new();
    for line in text.lines() {
        let (mut rest, mut times) = (line.trim(), Vec::new());
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|rest| rest.split_once(']'))
        {
            times.extend(stamp(tag));
            rest = after.trim_start();
        }
        lines.extend(times.into_iter().map(|time| (time, rest.to_owned())));
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines
}

fn pick(found: &Value, seconds: f64) -> Option<Lines> {
    found
        .as_array()?
        .iter()
        .filter(|entry| {
            entry["duration"]
                .as_f64()
                .is_some_and(|duration| (duration - seconds).abs() <= TOLERANCE)
        })
        .filter_map(|entry| entry["syncedLyrics"].as_str())
        .map(synced)
        .find(|lines| lines.iter().any(|(_, line)| !line.is_empty()))
}

fn bare(title: &str) -> &str {
    let ends = [" - ", " (feat", " (with", " [feat"]
        .iter()
        .filter_map(|mark| title.find(mark));
    title[..ends.min().unwrap_or(title.len())].trim()
}

pub fn fetch(title: &str, artist: &str, duration: f64) {
    let song = (title.to_owned(), artist.to_owned());
    let artist = artist.split(", ").next().unwrap_or_default();
    net::get(
        SEARCH,
        &[("track_name", bare(title)), ("artist_name", artist)],
        move |found| {
            let lines = found
                .and_then(|found| pick(&found, duration))
                .unwrap_or_default();
            let song = song.clone();
            post(move |ui| ui.lyrics_found(song, lines));
        },
    );
}

pub fn around(lines: &Lines, position: f64) -> (Option<&str>, Option<&(f64, String)>) {
    let next = lines.partition_point(|(time, _)| *time <= position);
    (
        next.checked_sub(1).map(|index| lines[index].1.as_str()),
        lines.get(next),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lines_follow_the_song() {
        let lines = synced("[ar:Ktoś]\n[00:05.50]raz\n[00:01.00][00:09.25] dwa");
        assert_eq!(
            lines
                .iter()
                .map(|(_, line)| line.as_str())
                .collect::<Vec<_>>(),
            ["dwa", "raz", "dwa"]
        );
        assert_eq!(around(&lines, 0.0), (None, Some(&lines[0])));
        assert_eq!(around(&lines, 6.0), (Some("raz"), Some(&lines[2])));
        assert_eq!(around(&lines, 99.0), (Some("dwa"), None));
    }

    #[test]
    fn impossible_times_are_ignored() {
        assert!(synced("[00:inf]a\n[00:NaN]b\n[00:-5]c\n[99999999:00]d").is_empty());
    }

    #[test]
    fn another_recording_is_skipped() {
        let entry = |duration| json!([{"duration": duration, "syncedLyrics": "[00:01.00]a"}]);
        assert!(pick(&entry(240.0), 200.0).is_none());
        assert!(pick(&entry(201.0), 200.0).is_some());
        assert_eq!(bare("Morze (feat. Ktoś)"), "Morze");
    }
}
