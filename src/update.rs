use serde_json::Value;

use crate::settings::{self, Key};
use crate::{after, net, post};

const RELEASES: &str = "https://api.github.com/repos/mati9012/skerry/releases/latest";
const DOWNLOADS: &str = "https://github.com/mati9012/skerry/";
const DAY: f64 = 86_400.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub url: String,
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version
        .trim_start_matches('v')
        .split('.')
        .map(|part| part.parse().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

fn parse(release: &Value, current: &str) -> Option<Update> {
    let tag = release["tag_name"].as_str()?;
    if numbers(tag)? <= numbers(current)? {
        return None;
    }
    let url = release["assets"]
        .as_array()?
        .iter()
        .filter_map(|asset| asset["browser_download_url"].as_str())
        .find(|url| url.starts_with(DOWNLOADS) && url.ends_with(".dmg"))?;
    Some(Update {
        version: tag.trim_start_matches('v').into(),
        url: url.into(),
    })
}

pub fn watch() {
    if settings::on(Key::Updates) {
        check(false);
    }
    after(DAY, watch);
}

pub fn check(asked: bool) {
    net::get(RELEASES, &[], move |release| {
        let reached = release.is_some();
        let update = release.and_then(|release| parse(&release, env!("CARGO_PKG_VERSION")));
        post(move |ui| ui.update_found(update, asked, reached));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(tag: &str, url: &str) -> Value {
        json!({"tag_name": tag, "assets": [{"browser_download_url": url}]})
    }

    #[test]
    fn only_newer_versions_are_offered() {
        let url = "https://github.com/mati9012/skerry/releases/download/v0.10.0/Skerry.dmg";
        assert_eq!(
            parse(&release("v0.10.0", url), "0.9.1").unwrap().version,
            "0.10.0"
        );
        assert_eq!(parse(&release("v0.9.1", url), "0.9.1"), None);
        assert_eq!(parse(&release("v0.9.0", url), "0.9.1"), None);
        assert_eq!(parse(&release("nightly", url), "0.9.1"), None);
    }

    #[test]
    fn downloads_from_elsewhere_are_refused() {
        assert_eq!(
            parse(
                &release("v9.0.0", "https://example.com/Skerry.dmg"),
                "0.1.0"
            ),
            None
        );
    }
}
