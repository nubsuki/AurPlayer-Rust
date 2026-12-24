use std::{collections::BTreeSet, fs, io, path::PathBuf, sync::Mutex};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MiniPlayerTheme {
    #[default]
    Glossy,
    /// The song's image as the background.
    Thumbnail,
    Midnight,
    Crimson,
    Emerald,
    Violet,
    Nord,
    Amber,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub minimize_to_tray: bool,
    /// Only used while `minimize_to_tray` is on.
    pub mini_player: bool,
    pub mini_player_theme: MiniPlayerTheme,
    pub mini_player_on_top: bool,
    /// Where the user last put the mini player, in screen pixels.
    pub mini_player_position: Option<(i32, i32)>,
    pub discord_status: bool,
    /// The name in Listen Along. Empty until the user picks one.
    pub username: String,
    /// Hosts a party on startup, and again after leaving someone else's.
    pub auto_host: bool,
    /// Folder names of the plugins that are on.
    pub enabled_plugins: BTreeSet<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            minimize_to_tray: false,
            mini_player: false,
            mini_player_theme: MiniPlayerTheme::default(),
            mini_player_on_top: true,
            mini_player_position: None,
            discord_status: false,
            username: String::new(),
            auto_host: false,
            enabled_plugins: BTreeSet::new(),
        }
    }
}

/// Keeps the settings in `settings.json`.
pub struct SettingsStore {
    path: PathBuf,
    current: Mutex<Settings>,
}

impl SettingsStore {
    /// Uses the defaults if the file is missing or broken.
    pub fn load(config_dir: PathBuf) -> Self {
        let path = config_dir.join("settings.json");
        let current = fs::read_to_string(&path)
            .ok()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        Self { path, current: Mutex::new(current) }
    }

    pub fn get(&self) -> Settings {
        self.current.lock().unwrap().clone()
    }

    /// Changes the settings and saves them.
    pub fn update(&self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let mut current = self.current.lock().unwrap();
        let mut updated = current.clone();
        change(&mut updated);

        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&self.path, serde_json::to_string_pretty(&updated)?)?;
        *current = updated;
        Ok(())
    }
}
