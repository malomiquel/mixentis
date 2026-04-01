mod commands;
mod config;
mod cookies;
mod deezer_arl;
mod http;
mod jobs;
mod models;
mod services;
mod store;
mod utils;

use std::sync::{Arc, Mutex};

use tauri::Manager;

use commands::{
    delete_deezer_arl, disconnect_provider, get_cookies_status, get_deezer_arl_status,
    get_deezer_playlists, get_downloads_directory, get_fuvi_playlists, get_job,
    get_soundcloud_playlists, get_soundcloud_status, list_jobs, pick_downloads_directory,
    save_deezer_arl, set_downloads_directory, soundcloud_disconnect, start_job, upload_cookies_json,
};
use config::{initialize_paths, AppState};
use store::JobStore;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let paths = initialize_paths(app.handle())?;
            app.manage(AppState {
                jobs: Arc::new(JobStore::new()),
                paths: Mutex::new(paths),
            });
            Ok(())
        })
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            get_cookies_status,
            upload_cookies_json,
            disconnect_provider,
            get_deezer_playlists,
            get_fuvi_playlists,
            get_downloads_directory,
            set_downloads_directory,
            pick_downloads_directory,
            list_jobs,
            get_job,
            start_job,
            get_soundcloud_status,
            get_soundcloud_playlists,
            soundcloud_disconnect,
            save_deezer_arl,
            get_deezer_arl_status,
            delete_deezer_arl,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
