//! Functions that our own pages in `ui/` can call. YouTube Music cannot call them.

use std::{collections::HashMap, path::PathBuf};

use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt;

use crate::{
    listen_along::{self, OpenParty, Status},
    mini_player::{self, Control, PlayerState},
    plugin_server::{self, PluginSettings},
    plugins::{self, Detail, PluginInfo},
    settings::{MiniPlayerTheme, Settings, SettingsStore},
    tray,
    updates::{self, Releases},
    window,
};

type CommandResult = Result<(), String>;

#[tauri::command]
pub fn get_settings(settings: State<SettingsStore>) -> Settings {
    settings.get()
}

// Not in our settings file, because the system stores this itself.
#[tauri::command]
pub fn get_start_with_system(app: AppHandle) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_start_with_system(app: AppHandle, enabled: bool) -> CommandResult {
    let autostart = app.autolaunch();
    let result = if enabled { autostart.enable() } else { autostart.disable() };
    result.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_minimize_to_tray(
    app: AppHandle,
    settings: State<SettingsStore>,
    enabled: bool,
) -> CommandResult {
    settings
        .update(|s| s.minimize_to_tray = enabled)
        .map_err(|e| e.to_string())?;
    tray::set_visible(&app, enabled).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_mini_player(settings: State<SettingsStore>, enabled: bool) -> CommandResult {
    settings.update(|s| s.mini_player = enabled).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_mini_player_theme(
    settings: State<SettingsStore>,
    theme: MiniPlayerTheme,
) -> CommandResult {
    settings.update(|s| s.mini_player_theme = theme).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_mini_player_on_top(settings: State<SettingsStore>, enabled: bool) -> CommandResult {
    settings.update(|s| s.mini_player_on_top = enabled).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_mini_player_position(app: AppHandle) -> CommandResult {
    mini_player::save_position(&app).map_err(|e| e.to_string())
}

// Async, because it would freeze the app on the main thread.
#[tauri::command(async)]
pub fn get_player_state(app: AppHandle) -> Result<Option<PlayerState>, String> {
    mini_player::state(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn control_player(app: AppHandle, action: Control) -> CommandResult {
    mini_player::control(&app, action).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn show_main_window(app: AppHandle) -> CommandResult {
    window::show(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_discord_status(settings: State<SettingsStore>, enabled: bool) -> CommandResult {
    settings.update(|s| s.discord_status = enabled).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_username(settings: State<SettingsStore>, name: String) -> Result<String, String> {
    let name = listen_along::check_username(&name)?;
    settings.update(|s| s.username = name.clone()).map_err(|e| e.to_string())?;
    Ok(name)
}

#[tauri::command]
pub fn set_auto_host(settings: State<SettingsStore>, enabled: bool) -> CommandResult {
    settings.update(|s| s.auto_host = enabled).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_party_status(app: AppHandle) -> Status {
    listen_along::status(&app)
}

// Async, because they wait for the server.

#[tauri::command(async)]
pub fn list_open_parties() -> Result<Vec<OpenParty>, String> {
    listen_along::open_parties()
}

#[tauri::command(async)]
pub fn list_party_members(code: String) -> Result<Vec<String>, String> {
    listen_along::members(&code)
}

#[tauri::command(async)]
pub fn join_party(app: AppHandle, code: String) -> CommandResult {
    listen_along::join(&app, &code)
}

#[tauri::command]
pub fn host_party(app: AppHandle) -> CommandResult {
    listen_along::host(&app)
}

#[tauri::command]
pub fn stop_party(app: AppHandle) -> CommandResult {
    listen_along::stop(&app)
}

#[tauri::command]
pub fn list_plugins(app: AppHandle) -> Result<Vec<PluginInfo>, String> {
    plugins::list(&app).map_err(|e| e.to_string())
}

// Async, because it would freeze the app on the main thread.
#[tauri::command(async)]
pub fn plugin_statuses(app: AppHandle) -> Result<HashMap<String, String>, String> {
    plugins::statuses(&app).map_err(|e| e.to_string())
}

// These reload the player. They must be async, or the app freezes on Windows.

#[tauri::command(async)]
pub fn install_plugin(app: AppHandle, path: PathBuf) -> CommandResult {
    plugins::install(&app, &path)?;
    reload_player(&app)
}

#[tauri::command(async)]
pub fn uninstall_plugin(app: AppHandle, id: String) -> CommandResult {
    plugins::uninstall(&app, &id)?;
    reload_player(&app)
}

/// Lets a plugin's panel replace the plugin's own script.
#[tauri::command(async)]
pub fn update_plugin(
    app: AppHandle,
    id: String,
    script: String,
    details: Vec<Detail>,
) -> CommandResult {
    if plugins::update(&app, &id, &script, details)? {
        reload_player(&app)?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn set_plugin_enabled(app: AppHandle, id: String, enabled: bool) -> CommandResult {
    plugins::set_enabled(&app, &id, enabled).map_err(|e| e.to_string())?;
    reload_player(&app)
}

fn reload_player(app: &AppHandle) -> CommandResult {
    window::reload_with_plugins(app).map_err(|e| e.to_string())
}

// Plugin panels use these, see `panel-api.js`.

#[tauri::command]
pub fn load_plugin_settings(app: AppHandle, id: String) -> Result<PluginSettings, String> {
    plugin_server::load_settings(&app, &id)
}

#[tauri::command]
pub fn save_plugin_settings(app: AppHandle, id: String, settings: PluginSettings) -> CommandResult {
    plugin_server::save_settings(&app, &id, settings)
}

// Async, because it would freeze the app on the main thread.
#[tauri::command(async)]
pub fn load_plugin_shared(app: AppHandle, id: String) -> Result<Option<Value>, String> {
    plugins::shared(&app, &id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn tell_plugin(app: AppHandle, id: String, message: Value) -> CommandResult {
    plugins::tell(&app, &id, &message).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_plugins_folder(app: AppHandle) -> CommandResult {
    let folder = plugins::folder(&app).map_err(|e| e.to_string())?;
    tauri_plugin_opener::open_path(folder, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

// Async, because it waits for GitHub.
#[tauri::command(async)]
pub fn check_releases(app: AppHandle) -> Result<Releases, String> {
    updates::check(&app.package_info().version)
}

#[tauri::command]
pub fn open_github() -> CommandResult {
    tauri_plugin_opener::open_url(updates::PROJECT, None::<&str>).map_err(|e| e.to_string())
}

// Async, because it waits for the download.
#[tauri::command(async)]
pub fn download_update(app: AppHandle) -> Result<String, String> {
    updates::download(&app)
}

#[tauri::command]
pub fn install_update(app: AppHandle) -> CommandResult {
    updates::install(&app)
}

#[tauri::command]
pub fn show_options(app: AppHandle, open: bool) -> CommandResult {
    window::show_options(&app, open).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn refresh(app: AppHandle) -> CommandResult {
    window::refresh(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}
