//! Reads the releases on GitHub, for the release notes and the update check.

use semver::Version;
use serde::{Deserialize, Serialize};

use crate::listen_along::http;

pub const PROJECT: &str = "https://github.com/nubsuki/AurPlayer-Rust";
pub const LATEST_RELEASE: &str = "https://github.com/nubsuki/AurPlayer-Rust/releases/latest";
const API: &str = "https://api.github.com/repos/nubsuki/AurPlayer-Rust/releases";

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    /// The release notes.
    body: Option<String>,
    prerelease: bool,
}

#[derive(Serialize)]
pub struct Release {
    version: String,
    notes: String,
}

#[derive(Serialize)]
pub struct Releases {
    /// The one we are running, or `None` if it is not on GitHub.
    current: Option<Release>,
    /// The newest one, if it is newer than ours.
    update: Option<Release>,
}

pub fn check(current: &Version) -> Result<Releases, String> {
    let mut answer = http().get(API).call().map_err(|_| "GitHub cannot be reached")?;
    match answer.status().as_u16() {
        200 => {}
        404 => return Err("there are no releases yet".into()),
        _ => return Err("GitHub is busy, try again later".into()),
    }
    let releases: Vec<GithubRelease> =
        answer.body_mut().read_json().map_err(|_| "GitHub sent a bad answer")?;

    let mut found = Releases { current: None, update: None };
    let mut newest = current.clone();
    for release in releases {
        let Some(version) = parse(&release.tag_name) else { continue };
        let info = Release { version: short(&version), notes: release.body.unwrap_or_default() };
        if version == *current {
            found.current = Some(info);
        } else if version > newest && !release.prerelease {
            newest = version;
            found.update = Some(info);
        }
    }
    Ok(found)
}

/// Shows 1.2.0 as 1.2.
pub fn short(version: &Version) -> String {
    let version = version.to_string();
    version.strip_suffix(".0").unwrap_or(&version).to_owned()
}

/// Reads release names such as v1.2 or v1.2.3.
fn parse(tag: &str) -> Option<Version> {
    let version = tag.trim_start_matches('v');
    Version::parse(version).or_else(|_| Version::parse(&format!("{version}.0"))).ok()
}
