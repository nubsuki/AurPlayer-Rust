//! Plugins. Each one is a folder with a `plugin.json` and a script that runs on
//! the YouTube Music page.

use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{settings::SettingsStore, window};

/// Plugins only run on this site, so never on the Google sign-in page.
const PLUGIN_HOST: &str = "music.youtube.com";
/// Where plugins put their status text in the page.
const STATUS_VARIABLE: &str = "window.__aurplayerStatus";
const MAX_STATUS_LENGTH: usize = 500;

#[derive(Deserialize)]
struct Manifest {
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default = "default_script")]
    script: String,
    /// Extra facts to show on the plugin's card.
    #[serde(default)]
    details: Vec<Detail>,
    /// A page to show on the plugin's card, see `panels.rs`.
    panel: Option<String>,
    /// The sites that the panel may connect to.
    #[serde(default)]
    hosts: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Detail {
    label: String,
    value: String,
}

fn default_script() -> String {
    "main.js".into()
}

/// What the options page shows for a plugin.
#[derive(Serialize)]
pub struct PluginInfo {
    /// The plugin's folder name.
    id: String,
    name: String,
    version: String,
    description: String,
    details: Vec<Detail>,
    panel: Option<String>,
    enabled: bool,
    /// Why the plugin cannot be used, if it is broken.
    error: Option<String>,
}

/// The plugins folder. Creates it if needed.
pub fn folder(app: &AppHandle) -> tauri::Result<PathBuf> {
    let folder = app.path().app_config_dir()?.join("plugins");
    fs::create_dir_all(&folder)?;
    Ok(folder)
}

pub fn list(app: &AppHandle) -> tauri::Result<Vec<PluginInfo>> {
    let enabled = app.state::<SettingsStore>().get().enabled_plugins;
    let plugins = installed(app)?.into_iter().map(|(id, path)| {
        let enabled = enabled.contains(&id);
        match load(&path) {
            Ok((manifest, _)) => PluginInfo {
                id,
                name: manifest.name,
                version: manifest.version,
                description: manifest.description,
                details: manifest.details,
                panel: manifest.panel,
                enabled,
                error: None,
            },
            Err(error) => PluginInfo {
                name: id.clone(),
                id,
                version: String::new(),
                description: String::new(),
                details: Vec::new(),
                panel: None,
                enabled,
                error: Some(error),
            },
        }
    });
    Ok(plugins.collect())
}

/// Copies a plugin into the plugins folder and turns it on. Skips subfolders.
pub fn install(app: &AppHandle, source: &Path) -> Result<(), String> {
    let id = source.file_name().ok_or("not a plugin folder")?.to_string_lossy().into_owned();
    if !source.is_dir() {
        return Err(format!("{id} is not a folder: drop the plugin's whole folder"));
    }
    load(source).map_err(|e| format!("{id} is not a plugin: {e}"))?;

    let target = folder(app).map_err(|e| e.to_string())?.join(&id);
    let copy = || -> io::Result<()> {
        if target.exists() {
            // Dropped from the plugins folder itself: nothing to copy.
            if target.canonicalize()? == source.canonicalize()? {
                return Ok(());
            }
            fs::remove_dir_all(&target)?;
        }
        fs::create_dir(&target)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            if entry.path().is_file() {
                fs::copy(entry.path(), target.join(entry.file_name()))?;
            }
        }
        Ok(())
    };
    copy().map_err(|e| format!("could not install {id}: {e}"))?;
    set_enabled(app, &id, true).map_err(|e| e.to_string())
}

/// Deletes a plugin's folder and its saved setting.
pub fn uninstall(app: &AppHandle, id: &str) -> Result<(), String> {
    let path = find(app, id).ok_or("this plugin is not installed")?;
    fs::remove_dir_all(path).map_err(|e| format!("could not delete {id}: {e}"))?;
    set_enabled(app, id, false).map_err(|e| e.to_string())
}

/// Replaces a plugin's script and details. Returns whether the script changed.
pub fn update(
    app: &AppHandle,
    id: &str,
    script: &str,
    details: Vec<Detail>,
) -> Result<bool, String> {
    let path = find(app, id).ok_or("this plugin is not installed")?;
    let (manifest, old_script) = load(&path)?;

    let manifest_path = path.join("plugin.json");
    let write = || -> io::Result<()> {
        let mut json: serde_json::Value = serde_json::from_str(&read(&manifest_path).map_err(io::Error::other)?)?;
        json["details"] = serde_json::to_value(details)?;
        fs::write(path.join(&manifest.script), script)?;
        fs::write(&manifest_path, serde_json::to_string_pretty(&json)?)
    };
    write().map_err(|e| format!("could not update {id}: {e}"))?;
    Ok(script != old_script)
}

/// The sites that a plugin's panel may connect to.
pub fn hosts(app: &AppHandle, id: &str) -> Option<Vec<String>> {
    load(&find(app, id)?).ok().map(|(manifest, _)| manifest.hosts)
}

pub fn read_file(app: &AppHandle, id: &str, name: &str) -> Option<Vec<u8>> {
    is_file_name(name).then(|| fs::read(find(app, id)?.join(name)).ok())?
}

pub fn set_enabled(app: &AppHandle, id: &str, enabled: bool) -> io::Result<()> {
    app.state::<SettingsStore>().update(|settings| {
        if enabled {
            settings.enabled_plugins.insert(id.to_owned());
        } else {
            settings.enabled_plugins.remove(id);
        }
    })
}

/// The scripts of all plugins that are on.
pub fn enabled_scripts(app: &AppHandle) -> tauri::Result<Vec<String>> {
    let enabled = app.state::<SettingsStore>().get().enabled_plugins;
    let mut scripts = Vec::new();
    for (id, path) in installed(app)? {
        if !enabled.contains(&id) {
            continue;
        }
        match load(&path) {
            Ok((_, script)) => scripts.push(wrap(&id, &script)),
            Err(e) => eprintln!("skipping plugin {id}: {e}"),
        }
    }
    Ok(scripts)
}

/// Makes a script run only on YouTube Music, and gives it the `aurplayer` object.
fn wrap(id: &str, script: &str) -> String {
    let id = serde_json::Value::from(id);
    format!(
        r#"if (location.hostname === "{PLUGIN_HOST}") ((aurplayer) => {{
{script}
}})({{
  setStatus: (text) => {{ ({STATUS_VARIABLE} ??= {{}})[{id}] = String(text); }},
}});"#
    )
}

/// Reads each plugin's status text from the page. Do not call on the main thread.
pub fn statuses(app: &AppHandle) -> tauri::Result<HashMap<String, String>> {
    // The page can put anything here, so only accept short text.
    let mut statuses: HashMap<String, String> =
        window::eval_music(app, STATUS_VARIABLE)?.unwrap_or_default();
    statuses.retain(|_, text| text.chars().count() <= MAX_STATUS_LENGTH);
    Ok(statuses)
}

fn find(app: &AppHandle, id: &str) -> Option<PathBuf> {
    let mut plugins = installed(app).ok()?.into_iter();
    plugins.find(|(installed, _)| installed == id).map(|(_, path)| path)
}

/// The id (folder name) and path of every plugin.
fn installed(app: &AppHandle) -> tauri::Result<Vec<(String, PathBuf)>> {
    let entries = fs::read_dir(folder(app)?)?.collect::<io::Result<Vec<_>>>()?;
    let mut plugins: Vec<_> = entries
        .into_iter()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path()))
        .collect();
    plugins.sort();
    Ok(plugins)
}

/// Reads and checks a plugin's `plugin.json` and script.
fn load(plugin: &Path) -> Result<(Manifest, String), String> {
    let json = read(&plugin.join("plugin.json"))?;
    let manifest: Manifest =
        serde_json::from_str(&json).map_err(|e| format!("plugin.json is not valid: {e}"))?;

    let files = [Some(&manifest.script), manifest.panel.as_ref()];
    if !files.into_iter().flatten().all(|file| is_file_name(file)) {
        return Err("\"script\" and \"panel\" must be files inside the plugin's folder".into());
    }
    let is_host = |host: &String| {
        host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
    };
    if !manifest.hosts.iter().all(is_host) {
        return Err("\"hosts\" must be plain names, such as example.com".into());
    }
    let script = read(&plugin.join(&manifest.script))?;
    Ok((manifest, script))
}

/// Stops plugins from reaching files outside their folder.
fn is_file_name(name: &str) -> bool {
    !name.contains(['/', '\\', ':']) && Path::new(name).file_name() == Some(name.as_ref())
}

fn read(path: &Path) -> Result<String, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let text = fs::read_to_string(path).map_err(|e| format!("could not read {name}: {e}"))?;
    // Some Windows editors add an invisible character at the start.
    Ok(text.trim_start_matches('\u{feff}').to_string())
}
