//! Finding out from GitHub's answer whether there's a newer version, and which file to get.

use serde::Deserialize;

/// Where a download has to come from. Anything else is refused.
const DOWNLOADS: &str = "https://github.com/Nightwolves597/PureFrame/releases/download/";
pub const LATEST: &str = "https://api.github.com/repos/Nightwolves597/PureFrame/releases/latest";
/// PureFrame is about 1 MB. Something far bigger isn't it.
pub const MOST_BYTES: usize = 40 << 20;

#[derive(Clone, PartialEq, Debug)]
pub struct Release {
    pub version: String,
    pub url: String,
    /// What the file must add up to, as GitHub measured it when it was uploaded.
    pub sha256: String,
}

/// How far a check or an update is.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Update {
    #[default]
    Idle,
    Checking,
    Latest,
    Available(Release),
    Downloading(u8),
    /// The new file is next to the old one, checked and ready to take over.
    Ready(String),
    Failed(String),
}

impl Update {
    pub fn is_busy(&self) -> bool {
        matches!(self, Update::Checking | Update::Downloading(_) | Update::Ready(_))
    }
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

fn numbers(v: &str) -> Option<[u32; 3]> {
    let mut parts = v.split('.').map(|p| p.parse().ok());
    let n = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(n)
}

/// The newer version in GitHub's answer, or None if you have the latest. `arch` is "x64" or "arm64".
pub fn newer(json: &[u8], mine: &str, arch: &str) -> Result<Option<Release>, String> {
    let a: Answer = serde_json::from_slice(json).map_err(|_| "GitHub's answer didn't make sense")?;
    let version = a.tag_name.trim_start_matches('v').to_string();
    let theirs = numbers(&version).ok_or("GitHub's answer has no version number")?;
    if theirs <= numbers(mine).unwrap_or_default() {
        return Ok(None);
    }
    let wanted = format!("PureFrame-{version}-win-{arch}.exe");
    let file = a.assets.into_iter().find(|f| f.name == wanted).ok_or("The new version has no file for this PC yet")?;
    let sha256 = file.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).filter(|h| h.len() == 64).ok_or("The new file has no checksum")?;
    if file.browser_download_url != format!("{DOWNLOADS}v{version}/{wanted}") {
        return Err("The new file isn't where it should be".into());
    }
    Ok(Some(Release { version, sha256: sha256.to_lowercase(), url: file.browser_download_url }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(version: &str, url: &str, digest: &str) -> String {
        format!(
            r#"{{"tag_name":"v{version}","other":1,"assets":[
            {{"name":"PureFrame-{version}-win-arm64.exe","browser_download_url":"x","digest":null}},
            {{"name":"PureFrame-{version}-win-x64.exe","browser_download_url":"{url}","digest":{digest}}}]}}"#
        )
    }
    fn good(version: &str) -> String {
        answer(version, &format!("{DOWNLOADS}v{version}/PureFrame-{version}-win-x64.exe"), &format!("\"sha256:{}\"", "AB".repeat(32)))
    }

    #[test]
    fn only_newer_versions_count() {
        let found = |v: &str, mine: &str| newer(good(v).as_bytes(), mine, "x64").unwrap().map(|r| r.version);
        assert_eq!(found("2.3.1", "2.3.0").as_deref(), Some("2.3.1"));
        assert_eq!(found("2.10.0", "2.9.9").as_deref(), Some("2.10.0"));
        assert_eq!(found("2.3.0", "2.3.0"), None);
        assert_eq!(found("2.2.9", "2.3.0"), None);
    }

    #[test]
    fn a_file_from_elsewhere_or_without_a_checksum_is_refused() {
        let sum = format!("\"sha256:{}\"", "ab".repeat(32));
        let url = format!("{DOWNLOADS}v9.0.0/PureFrame-9.0.0-win-x64.exe");
        for bad in [answer("9.0.0", "https://evil.example/PureFrame-9.0.0-win-x64.exe", &sum), answer("9.0.0", &url, "null"), answer("9.0.0", &url, "\"sha256:12\"")] {
            assert!(newer(bad.as_bytes(), "2.3.0", "x64").is_err());
        }
        assert!(newer(good("9.0.0").as_bytes(), "2.3.0", "arm64").is_err());
        assert!(newer(b"<html>", "2.3.0", "x64").is_err());
        assert!(newer(good("nine").as_bytes(), "2.3.0", "x64").is_err());
    }
}
