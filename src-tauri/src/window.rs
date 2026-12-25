//! The main window. It has two webviews: `shell` (top bar and options) and
//! `music` (YouTube Music), which covers the options until it is hidden.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use serde::de::DeserializeOwned;
use tauri::{
    webview::{Color, WebviewBuilder},
    window::WindowBuilder,
    App, AppHandle, LogicalPosition, LogicalSize, Manager, Url, Webview, WebviewUrl, Window,
    WindowEvent,
};

use crate::{links, mini_player, plugins, settings::SettingsStore};

const HOME: &str = "https://music.youtube.com/";
/// Keep in sync with `--topbar-height` in `ui/style.css`.
const TOPBAR_HEIGHT: f64 = 38.0;
const BACKGROUND: Color = Color(7, 7, 10, 255);

#[derive(Default)]
struct OptionsOpen(AtomicBool);

pub fn create(app: &App) -> tauri::Result<()> {
    app.manage(OptionsOpen::default());

    let window = WindowBuilder::new(app, "main")
        .title("AurPlayer")
        .inner_size(1280.0, 800.0)
        .min_inner_size(800.0, 600.0)
        .decorations(false)
        .background_color(BACKGROUND)
        .build()?;

    let (width, height) = logical_size(&window)?;
    window.add_child(
        WebviewBuilder::new("shell", WebviewUrl::default()).background_color(BACKGROUND),
        LogicalPosition::new(0.0, 0.0),
        LogicalSize::new(width, height),
    )?;
    add_music(&window, HOME.parse().unwrap())?;

    let handle = window.clone();
    window.on_window_event(move |event| {
        if let Err(e) = on_event(&handle, event) {
            eprintln!("window event failed: {e}");
        }
    });
    Ok(())
}

pub fn show(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_window("main") else { return Ok(()) };
    window.show()?;
    window.unminimize()?;
    window.set_focus()?;
    mini_player::update(app);
    update_visibility(&window)
}

/// Shows the window, or hides it if it is already showing.
pub fn toggle(app: &AppHandle) -> tauri::Result<()> {
    match app.get_window("main") {
        Some(window) if window.is_visible()? && !window.is_minimized()? => hide(&window),
        _ => show(app),
    }
}

pub fn show_options(app: &AppHandle, open: bool) -> tauri::Result<()> {
    app.state::<OptionsOpen>().0.store(open, Ordering::Relaxed);
    match app.get_window("main") {
        Some(window) => update_visibility(&window),
        None => Ok(()),
    }
}

pub fn refresh(app: &AppHandle) -> tauri::Result<()> {
    match app.get_webview("music") {
        Some(music) => music.reload(),
        None => Ok(()),
    }
}

/// Reopens YouTube Music on the same page. Plugins can only be added to a new webview.
pub fn reload_with_plugins(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_window("main") else { return Ok(()) };
    let mut url = HOME.parse().unwrap();
    if let Some(music) = window.get_webview("music") {
        url = music.url()?;
        music.close()?;
    }
    add_music(&window, url)?;
    update_visibility(&window)
}

/// Runs code in the YouTube Music page and returns the result, or `None` if there is
/// no valid answer. Do not call on the main thread.
pub fn eval_music<T: DeserializeOwned>(app: &AppHandle, code: &str) -> tauri::Result<Option<T>> {
    let Some(music) = app.get_webview("music") else { return Ok(None) };
    let (sender, receiver) = mpsc::channel();
    music.eval_with_callback(code, move |json| {
        let _ = sender.send(json);
    })?;
    let json = receiver.recv_timeout(Duration::from_secs(2)).ok();
    Ok(json.and_then(|json| serde_json::from_str(&json).ok()))
}

pub fn run_in_music(app: &AppHandle, code: &str) -> tauri::Result<()> {
    match app.get_webview("music") {
        Some(music) => music.eval(code),
        None => Ok(()),
    }
}

/// Songs only load after the page was visible once, so this shows it off-screen for a
/// moment. Do not call on the main thread.
pub fn wake_music(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_window("main") else { return Ok(()) };
    let Some(music) = window.get_webview("music") else { return Ok(()) };
    music.set_position(LogicalPosition::new(0.0, -10_000.0))?;
    music.show()?;
    thread::sleep(Duration::from_secs(1));
    update_visibility(&window)?;
    music.set_position(LogicalPosition::new(0.0, TOPBAR_HEIGHT))
}

fn add_music(window: &Window, url: Url) -> tauri::Result<()> {
    let mut music = WebviewBuilder::new("music", WebviewUrl::External(url))
        .background_color(BACKGROUND)
        .on_navigation(links::on_navigation)
        .on_new_window(|url, _| links::on_new_window(&url));
    for script in plugins::enabled_scripts(window.app_handle())? {
        music = music.initialization_script(script);
    }

    let (width, height) = logical_size(window)?;
    window.add_child(
        music,
        LogicalPosition::new(0.0, TOPBAR_HEIGHT),
        LogicalSize::new(width, height - TOPBAR_HEIGHT),
    )?;

    // Without this, the window cannot be resized from its top edge.
    window.set_resizable(false)?;
    window.set_resizable(true)
}

fn hide(window: &Window) -> tauri::Result<()> {
    window.hide()?;
    mini_player::update(window.app_handle());
    update_visibility(window)
}

fn on_event(window: &Window, event: &WindowEvent) -> tauri::Result<()> {
    match event {
        WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
            if !window.is_minimized()? {
                layout(window)?;
            }
            update_visibility(window)
        }
        WindowEvent::CloseRequested { api, .. } => {
            if window.state::<SettingsStore>().get().minimize_to_tray {
                api.prevent_close();
                hide(window)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn layout(window: &Window) -> tauri::Result<()> {
    let (width, height) = logical_size(window)?;
    if let Some(shell) = window.get_webview("shell") {
        shell.set_size(LogicalSize::new(width, height))?;
    }
    if let Some(music) = window.get_webview("music") {
        music.set_size(LogicalSize::new(width, height - TOPBAR_HEIGHT))?;
    }
    Ok(())
}

/// Saves CPU and memory by hiding webviews that cannot be seen. Music keeps playing.
fn update_visibility(window: &Window) -> tauri::Result<()> {
    let in_background = !window.is_visible()? || window.is_minimized()?;
    let options_open = window.state::<OptionsOpen>().0.load(Ordering::Relaxed);

    for webview in window.webviews() {
        let covered = webview.label() == "music" && options_open;
        if in_background || covered {
            webview.hide()?;
        } else {
            webview.show()?;
        }
        set_low_memory(&webview, in_background)?;
    }
    Ok(())
}

#[cfg(windows)]
fn set_low_memory(webview: &Webview, low: bool) -> tauri::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;

    let level = if low {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    webview.with_webview(move |webview| {
        let result = unsafe {
            webview
                .controller()
                .CoreWebView2()
                .and_then(|core| core.cast::<ICoreWebView2_19>())
                .and_then(|core| core.SetMemoryUsageTargetLevel(level))
        };
        if let Err(e) = result {
            eprintln!("could not change the memory target: {e}");
        }
    })
}

#[cfg(not(windows))]
fn set_low_memory(_webview: &Webview, _low: bool) -> tauri::Result<()> {
    Ok(())
}

fn logical_size(window: &Window) -> tauri::Result<(f64, f64)> {
    let size = window.inner_size()?.to_logical(window.scale_factor()?);
    Ok((size.width, size.height))
}
