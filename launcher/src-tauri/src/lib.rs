//! Hytale: Infinite launcher (Tauri app). All logic lives in `infinite_core`; this crate wires it
//! to the window: commands, events and the launch-session watcher.

#[cfg(windows)]
mod autoplay;
mod commands;
mod game_window;
mod mod_fit;
mod state;
mod watcher;
mod world_mods;

use tauri::{Emitter, Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be first: a second launch focuses the running launcher (and forwards .infpack files).
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
            if let Some(path) = commands::pack_file_from_args(&args) {
                let _ = app.emit("open-pack-file", path.to_string_lossy().into_owned());
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let state = state::AppState::init().map_err(|e| Box::new(std::io::Error::other(e.to_string())))?;
            let args: Vec<String> = std::env::args().collect();
            *state.pending_open.lock().expect("pending lock") = commands::pack_file_from_args(&args);
            watcher::recover(&state);
            let recovered = state.active_session().map(|a| (a.session.started_at, a.session.target));
            if recovered.is_none() {
                game_window::restore_menus(&state);
            }
            app.manage(state);
            watcher::spawn(app.handle().clone());
            if let Some((session, target)) = recovered {
                #[cfg(windows)]
                game_window::spawn(app.handle().clone(), session);
                if target != infinite_core::launch::VANILLA_TARGET {
                    world_mods::spawn(app.handle().clone(), session, target);
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing mid-session would leave the pack's folders standing in for the player's own
            // until the next start, so minimize instead and tell the UI why.
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<state::AppState>();
                if state.active_session().is_some() {
                    api.prevent_close();
                    let _ = window.minimize();
                    let _ = window.emit("close-blocked", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::get_environment,
            commands::take_pending_open,
            commands::get_settings,
            commands::save_settings,
            commands::select_target,
            commands::list_instances,
            commands::get_instance,
            commands::create_instance,
            commands::rename_instance,
            commands::delete_instance,
            commands::set_mod_enabled,
            commands::set_mods_enabled,
            commands::remove_mod,
            commands::add_local_mods,
            commands::import_manual_downloads,
            commands::open_path,
            commands::open_url,
            commands::cf_status,
            commands::cf_search,
            commands::cf_categories,
            commands::cf_mod_files,
            commands::cf_install,
            commands::list_pack_index,
            commands::install_pack,
            commands::update_pack,
            commands::check_pack_updates,
            commands::list_user_data_entries,
            commands::export_pack,
            commands::build_pack_archive,
            commands::get_news,
            mod_fit::get_mod_fit,
            mod_fit::play_misfits,
            commands::launch,
            commands::show_official_launcher,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Hytale: Infinite");
}
