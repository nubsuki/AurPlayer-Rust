//! Reads the releases on GitHub, for the release notes, and installs updates.

use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};

use semver::Version;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::listen_along::http;

pub const PROJECT: &str = "https://github.com/nubsuki/AurPlayer-Rust";
const API: &str = "https://api.github.com/repos/nubsuki/AurPlayer-Rust/releases";
/// Release files that start with this are installers. Same as in `release.yml`.
const INSTALLER: &str = "AurPlayer-Setup";
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const PROGRESS_EVENT: &str = "update-progress";

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    /// The release notes.
    body: Option<String>,
    prerelease: bool,
    assets: Vec<Asset>,
}

/// A file of a release.
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
}

#[derive(Serialize)]
pub struct Release {
    version: String,
    notes: String,
    #[serde(skip)]
    installer: Option<Asset>,
}

#[derive(Serialize)]
pub struct Releases {
    /// The one we are running, or `None` if it is not on GitHub.
    current: Option<Release>,
    /// The newest one, if it is newer than ours.
    update: Option<Release>,
}

#[derive(Default)]
pub struct Updater {
    /// The downloaded installer.
    installer: Mutex<Option<PathBuf>>,
    /// Whether to run it when the app closes.
    install: AtomicBool,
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
        let info = Release {
            version: short(&version),
            notes: release.body.unwrap_or_default(),
            installer: release.assets.into_iter().find(|file| file.name.starts_with(INSTALLER)),
        };
        if version == *current {
            found.current = Some(info);
        } else if version > newest && !release.prerelease && info.installer.is_some() {
            newest = version;
            found.update = Some(info);
        }
    }
    Ok(found)
}

/// Downloads the installer of the newest version, and returns that version.
pub fn download(app: &AppHandle) -> Result<String, String> {
    let update = check(&app.package_info().version)?.update.ok_or("there is no update")?;
    let installer = update.installer.ok_or("the update has no installer")?;
    let path = env::temp_dir().join(format!("{INSTALLER}-{}.exe", update.version));
    save(app, &installer, &path).map_err(|e| format!("the download failed: {e}"))?;
    *app.state::<Updater>().installer.lock().unwrap() = Some(path);
    Ok(update.version)
}

fn save(app: &AppHandle, installer: &Asset, path: &Path) -> io::Result<()> {
    let request = http().get(&installer.browser_download_url).config();
    let mut answer = request
        .timeout_global(Some(DOWNLOAD_TIMEOUT))
        .http_status_as_error(true)
        .build()
        .call()
        .map_err(io::Error::other)?;

    let mut content = answer.body_mut().as_reader();
    let mut file = File::create(path)?;
    let mut buffer = vec![0; 64 * 1024];
    let (mut done, mut shown) = (0, 0);
    loop {
        let count = content.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        file.write_all(&buffer[..count])?;
        done += count as u64;
        let percent = done * 100 / installer.size.max(1);
        if percent != shown {
            shown = percent;
            let _ = app.emit_to("shell", PROGRESS_EVENT, percent);
        }
    }
    if done != installer.size {
        return Err(io::Error::other("the file is not complete"));
    }
    Ok(())
}

/// Closes the app, so that `run_installer` can replace it.
pub fn install(app: &AppHandle) -> Result<(), String> {
    let updater = app.state::<Updater>();
    if updater.installer.lock().unwrap().is_none() {
        return Err("the update is not downloaded".into());
    }
    updater.install.store(true, Ordering::Relaxed);
    app.exit(0);
    Ok(())
}

/// Runs when the app closes. The installer uses the same folder, and opens the app again.
pub fn run_installer(app: &AppHandle) {
    let updater = app.state::<Updater>();
    if !updater.install.load(Ordering::Relaxed) {
        return;
    }
    let path = updater.installer.lock().unwrap().take();
    if let Some(path) = path {
        // Only shows the progress, and starts the app at the end.
        if let Err(e) = Command::new(path).args(["/P", "/R", "/UPDATE"]).spawn() {
            eprintln!("could not start the installer: {e}");
        }
    }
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
