//! The mini player: a small window that shows while the main window is in the tray.

use std::{sync::Mutex, thread};

use serde::{Deserialize, Serialize};
use tauri::{
    utils::config::WindowEffectsConfig,
    webview::PageLoadEvent,
    window::{Effect, EffectsBuilder},
    AppHandle, Manager, PhysicalPosition, Theme, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};

use crate::{
    listen_along,
    settings::{MiniPlayerTheme, Settings, SettingsStore},
    window,
};

const LABEL: &str = "mini-player";
const WIDTH: f64 = 340.0;
const HEIGHT: f64 = 116.0;
/// Gap to the screen edges when it opens in the corner.
const MARGIN: i32 = 16;

/// The current song, as shown in the mini player.
#[derive(Clone, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub image: String,
    /// In seconds.
    pub position: f64,
    /// In seconds, or 0 if unknown.
    pub duration: f64,
    pub playing: bool,
    pub ad: bool,
    liked: bool,
    /// Whether the host of a party controls the player.
    #[serde(default)]
    locked: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    PlayPause,
    Previous,
    Next,
    Like,
    /// Jump to this second of the song.
    Seek(f64),
}

/// Opens or closes the mini player to match the main window and the settings.
pub fn update(app: &AppHandle) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    let app = app.clone();
    // Uses its own thread, because opening a window here would freeze the app.
    thread::spawn(move || {
        let _guard = ONE_AT_A_TIME.lock();
        if let Err(e) = open_or_close(&app) {
            eprintln!("could not update the mini player: {e}");
        }
    });
}

fn open_or_close(app: &AppHandle) -> tauri::Result<()> {
    let settings = app.state::<SettingsStore>().get();
    let Some(main) = app.get_window("main") else { return Ok(()) };
    let wanted = settings.minimize_to_tray && settings.mini_player && !main.is_visible()?;

    match app.get_webview_window(LABEL) {
        None if wanted => open(app, &settings),
        Some(mini) if !wanted => mini.destroy(),
        _ => Ok(()),
    }
}

fn open(app: &AppHandle, settings: &Settings) -> tauri::Result<()> {
    let mini = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("mini-player.html".into()))
        .title("AurPlayer Mini Player")
        .inner_size(WIDTH, HEIGHT)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .transparent(true)
        .theme(Some(Theme::Dark))
        .effects(effects(settings.mini_player_theme))
        .always_on_top(settings.mini_player_on_top)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .on_page_load(|mini, page| {
            if let PageLoadEvent::Finished = page.event() {
                if let Err(e) = mini.show() {
                    eprintln!("could not show the mini player: {e}");
                }
            }
        })
        .build()?;

    if let Some(position) = start_position(&mini, settings.mini_player_position)? {
        mini.set_position(position)?;
    }

    // Closing it, for example with Alt+F4, goes back to the main window.
    let app = app.clone();
    mini.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if let Err(e) = window::show(&app) {
                eprintln!("could not show the main window: {e}");
            }
        }
    });
    Ok(())
}

fn effects(theme: MiniPlayerTheme) -> WindowEffectsConfig {
    let effects = EffectsBuilder::new();
    match theme {
        // Not `Acrylic`: Windows turns that off while the window has no focus.
        MiniPlayerTheme::Glossy => effects.effect(Effect::Blur).build(),
        _ => effects.build(),
    }
}

/// Uses the saved position, or the bottom right corner if that screen is gone.
fn start_position(
    mini: &WebviewWindow,
    saved: Option<(i32, i32)>,
) -> tauri::Result<Option<PhysicalPosition<i32>>> {
    let size = mini.outer_size()?.cast::<i32>();
    if let Some((x, y)) = saved {
        let (center_x, center_y) = (x + size.width / 2, y + size.height / 2);
        if mini.monitor_from_point(center_x.into(), center_y.into())?.is_some() {
            return Ok(Some(PhysicalPosition::new(x, y)));
        }
    }
    Ok(mini.primary_monitor()?.map(|monitor| {
        let area = monitor.work_area();
        PhysicalPosition::new(
            area.position.x + area.size.width as i32 - size.width - MARGIN,
            area.position.y + area.size.height as i32 - size.height - MARGIN,
        )
    }))
}

pub fn save_position(app: &AppHandle) -> tauri::Result<()> {
    let Some(mini) = app.get_webview_window(LABEL) else { return Ok(()) };
    let PhysicalPosition { x, y } = mini.outer_position()?;
    app.state::<SettingsStore>().update(|s| s.mini_player_position = Some((x, y)))?;
    Ok(())
}

/// Reads the current song, or `None` if there is none. Do not call on the main thread.
pub fn state(app: &AppHandle) -> tauri::Result<Option<PlayerState>> {
    let state = window::eval_music::<PlayerState>(app, include_str!("player-state.js"))?;
    Ok(state.map(|state| PlayerState { locked: listen_along::is_guest(app), ..state }))
}

/// Controls the song in the YouTube Music page.
pub fn control(app: &AppHandle, control: Control) -> tauri::Result<()> {
    if listen_along::is_guest(app) && !matches!(control, Control::Like) {
        return Ok(());
    }
    let click = |button: &str| format!("document.querySelector('{button}')?.click()");
    let code = match control {
        Control::PlayPause => click("#play-pause-button"),
        Control::Previous => click("ytmusic-player-bar .previous-button"),
        Control::Next => click("ytmusic-player-bar .next-button"),
        Control::Like => click("ytmusic-player-bar #button-shape-like button"),
        Control::Seek(seconds) => {
            format!("document.getElementById('movie_player')?.seekTo({seconds}, true)")
        }
    };
    window::run_in_music(app, &code)
}
