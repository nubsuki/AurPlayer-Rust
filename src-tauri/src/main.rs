#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod discord;
mod links;
mod listen_along;
mod mini_player;
mod panels;
mod plugin_server;
mod plugins;
mod secret;
mod settings;
mod socket_io;
mod tray;
mod updates;
mod window;

use settings::SettingsStore;
use tauri::{Manager, RunEvent};

fn main() {
    tauri::Builder::default()
        // Opening the app again shows the running window. Must be the first plugin.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Err(e) = window::show(app) {
                eprintln!("could not show the running window: {e}");
            }
        }))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .register_uri_scheme_protocol(panels::SCHEME, panels::serve)
        .register_asynchronous_uri_scheme_protocol(plugin_server::SCHEME, plugin_server::serve)
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::get_start_with_system,
            commands::set_start_with_system,
            commands::set_minimize_to_tray,
            commands::set_mini_player,
            commands::set_mini_player_theme,
            commands::set_mini_player_on_top,
            commands::save_mini_player_position,
            commands::get_player_state,
            commands::control_player,
            commands::show_main_window,
            commands::set_discord_status,
            commands::set_username,
            commands::set_auto_host,
            commands::get_party_status,
            commands::list_open_parties,
            commands::list_party_members,
            commands::host_party,
            commands::join_party,
            commands::stop_party,
            commands::list_plugins,
            commands::plugin_statuses,
            commands::install_plugin,
            commands::uninstall_plugin,
            commands::update_plugin,
            commands::set_plugin_enabled,
            commands::load_plugin_settings,
            commands::save_plugin_settings,
            commands::load_plugin_shared,
            commands::tell_plugin,
            commands::open_plugins_folder,
            commands::get_version,
            commands::check_releases,
            commands::open_github,
            commands::download_update,
            commands::install_update,
            commands::show_options,
            commands::refresh,
            commands::quit,
        ])
        .setup(|app| {
            let settings = SettingsStore::load(app.path().app_config_dir()?);
            let tray_enabled = settings.get().minimize_to_tray;
            app.manage(settings);
            app.manage(updates::Updater::default());

            // Must be before the window, which uses it.
            listen_along::start(app.handle().clone());
            window::create(app)?;
            tray::create(app, tray_enabled)?;
            discord::start(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to run AurPlayer")
        .run(|app, event| match event {
            RunEvent::ExitRequested { api, .. } => {
                if listen_along::leave_before_exit(app) {
                    api.prevent_exit();
                }
            }
            RunEvent::Exit => updates::run_installer(app),
            _ => {}
        });
}
