//! Plugins. Each one is a folder with a `plugin.json` and a script that runs on
//! the YouTube Music page.

use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Seek},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};
use zip::ZipArchive;

use crate::{plugin_server, settings::SettingsStore, window};

/// Plugins only run on this site, so never on the Google sign-in page.
const PLUGIN_HOST: &str = "music.youtube.com";
/// Where plugins put their status text in the page.
const STATUS_VARIABLE: &str = "window.__aurplayerStatus";
/// Where plugins put data for their panel, and wait for its messages.
const SHARED_VARIABLE: &str = "window.__aurplayerShared";
const LISTENERS_VARIABLE: &str = "window.__aurplayerListeners";
/// Gives scripts their `aurplayer` object. It uses the variables above.
const API: &str = include_str!("plugin-api.js");
const MAX_STATUS_LENGTH: usize = 500;
const MAX_ZIP_FILES: usize = 1000;
const MAX_ZIP_BYTES: u64 = 100 * 1024 * 1024;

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
    /// The only paths that the script may use on the user's server.
    #[serde(default, rename = "serverPaths")]
    server_paths: Vec<String>,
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

/// Installs a plugin's folder, or every plugin in a zip.
pub fn install(app: &AppHandle, source: &Path) -> Result<(), String> {
    if source.is_dir() {
        return install_folder(app, source);
    }
    let name = source.file_name().unwrap_or_default().to_string_lossy();
    if !name.to_lowercase().ends_with(".zip") {
        return Err(format!("{name} is not a plugin: drop its zip or its whole folder"));
    }

    let unpacked = app.path().app_config_dir().map_err(|e| e.to_string())?.join("unpacked-plugins");
    // Files from an earlier try that was interrupted.
    let _ = fs::remove_dir_all(&unpacked);
    let result = fs::File::open(source)
        .map_err(|e| e.to_string())
        .and_then(|zip| unpack(zip, &unpacked))
        .map_err(|e| format!("could not read {name}: {e}"))
        .and_then(|plugins| {
            if plugins.is_empty() {
                return Err(format!("there is no plugin in {name}"));
            }
            plugins.iter().try_for_each(|plugin| install_folder(app, plugin))
        });
    let _ = fs::remove_dir_all(&unpacked);
    result
}

/// Unpacks every folder that has a `plugin.json`. Skips subfolders.
fn unpack(zip: impl Read + Seek, target: &Path) -> Result<Vec<PathBuf>, String> {
    let mut zip = ZipArchive::new(zip).map_err(|e| e.to_string())?;
    if zip.len() > MAX_ZIP_FILES {
        return Err("it has too many files".into());
    }
    let mut folders: HashMap<String, PathBuf> = HashMap::new();
    let mut bytes_left = MAX_ZIP_BYTES;

    for index in 0..zip.len() {
        let file = zip.by_index(index).map_err(|e| e.to_string())?;
        // Some Windows apps write `\` in zips.
        let path = file.name().map_err(|e| e.to_string())?.replace('\\', "/");
        let Some((parent, name)) = path.rsplit_once('/') else { continue };
        let id = parent.rsplit('/').next().unwrap_or_default();
        // Stops a zip from writing files outside the target folder.
        if !is_file_name(name) || !is_file_name(id) {
            continue;
        }

        // Numbered, because two folders can have the same name.
        let number = folders.len().to_string();
        let folder = folders
            .entry(parent.to_owned())
            .or_insert_with(|| target.join(number).join(id));
        let write = || -> io::Result<u64> {
            fs::create_dir_all(&*folder)?;
            io::copy(&mut file.take(bytes_left + 1), &mut fs::File::create(folder.join(name))?)
        };
        let size = write().map_err(|e| format!("{name}: {e}"))?;
        bytes_left = bytes_left.checked_sub(size).ok_or("it is too big")?;
    }
    Ok(folders.into_values().filter(|folder| folder.join("plugin.json").is_file()).collect())
}

/// Copies a plugin into the plugins folder and turns it on. Skips subfolders.
fn install_folder(app: &AppHandle, source: &Path) -> Result<(), String> {
    let id = source.file_name().ok_or("not a plugin folder")?.to_string_lossy().into_owned();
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

/// Deletes a plugin's folder and its saved settings.
pub fn uninstall(app: &AppHandle, id: &str) -> Result<(), String> {
    let path = find(app, id).ok_or("this plugin is not installed")?;
    plugin_server::delete_settings(app, id)?;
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
        let mut json: Value = serde_json::from_str(&read(&manifest_path).map_err(io::Error::other)?)?;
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

/// Checks that a plugin is on, and lists this path in its `plugin.json`.
pub fn check_server_path(app: &AppHandle, id: &str, path: &str) -> Result<(), String> {
    let plugin = find(app, id).ok_or("this plugin is not installed")?;
    if !app.state::<SettingsStore>().get().enabled_plugins.contains(id) {
        return Err("this plugin is off".into());
    }
    let (manifest, _) = load(&plugin)?;
    if !manifest.server_paths.iter().any(|allowed| allowed == path) {
        return Err(format!("{path} is not in \"serverPaths\""));
    }
    Ok(())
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
    let id = Value::from(id);
    let server = Value::from(plugin_server::URL);
    format!(
        r#"if (location.hostname === "{PLUGIN_HOST}") ((aurplayer) => {{
{script}
}})(({API})({id}, {server}));"#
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

/// What a plugin's script shared with its panel. Do not call on the main thread.
pub fn shared(app: &AppHandle, id: &str) -> tauri::Result<Option<Value>> {
    window::eval_music(app, &format!("{SHARED_VARIABLE}?.[{}]", Value::from(id)))
}

/// Sends a message from a plugin's panel to its script.
pub fn tell(app: &AppHandle, id: &str, message: &Value) -> tauri::Result<()> {
    window::run_in_music(app, &format!("{LISTENERS_VARIABLE}?.[{}]?.({message})", Value::from(id)))
}

pub fn find(app: &AppHandle, id: &str) -> Option<PathBuf> {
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
    let is_path = |path: &String| {
        path.starts_with('/')
            && path.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-'))
    };
    if !manifest.server_paths.iter().all(is_path) {
        return Err("\"serverPaths\" must be plain paths, such as /api/download".into());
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

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::{write::SimpleFileOptions, ZipWriter};

    use super::*;

    /// Unpacks a zip with these files, and returns the plugins and all written files.
    fn unpack_files(test: &str, files: &[(&str, &str)]) -> (Vec<String>, usize) {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        let target = std::env::temp_dir().join(format!("aurplayer-test-{test}"));
        let _ = fs::remove_dir_all(&target);
        let plugins = unpack(zip.finish().unwrap(), &target.join("inside")).unwrap();

        let mut ids: Vec<_> = plugins
            .iter()
            .map(|plugin| plugin.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        ids.sort();
        // Everything must be in the target folder.
        let outside = fs::read_dir(&target).map_or(0, |entries| {
            entries.filter(|entry| entry.as_ref().unwrap().file_name() != "inside").count()
        });
        let _ = fs::remove_dir_all(&target);
        (ids, outside)
    }

    #[test]
    fn finds_every_plugin_in_a_zip() {
        let (ids, _) = unpack_files("plugins", &[
            ("clean-ui/plugin.json", "{}"),
            ("clean-ui/main.js", ""),
            ("AurPlayer-Plugins-main/adblock/plugin.json", "{}"),
            ("windows\\plugin.json", "{}"),
            ("other/readme.txt", ""),
            ("plugin.json", "{}"),
        ]);
        assert_eq!(ids, ["adblock", "clean-ui", "windows"]);
    }

    #[test]
    fn keeps_files_inside_the_folder() {
        let (ids, outside) = unpack_files("outside", &[
            ("../plugin.json", "{}"),
            ("../evil/plugin.json", "{}"),
            ("a/../../plugin.json", "{}"),
            ("a/..\\..\\main.js", ""),
            ("C:/plugin.json", "{}"),
        ]);
        assert_eq!(ids, ["evil"]);
        assert_eq!(outside, 0);
    }

    #[test]
    fn refuses_other_files() {
        assert!(unpack(Cursor::new(b"not a zip"), Path::new("unused")).is_err());
    }
}
