use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};
use tauri::{Manager, State};

use crate::models::DownloadsDirectoryResponse;
use crate::store::JobStore;
use crate::utils::{now_epoch_seconds, value_to_string};
use std::sync::Arc;

#[derive(Clone)]
pub struct AppPaths {
    pub base_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub default_downloads_dir: PathBuf,
    pub settings_file: PathBuf,
    pub deezer_arl_file: PathBuf,
    pub fuvi_cookies_file: PathBuf,
    pub soundcloud_cookies_file: PathBuf,
}

pub struct AppState {
    pub jobs: Arc<JobStore>,
    pub paths: Mutex<AppPaths>,
}

pub fn initialize_paths(app: &tauri::AppHandle) -> Result<AppPaths, String> {
    let fallback = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("data")
        .join("fuvi-clan");

    let base_dir = app
        .path()
        .app_data_dir()
        .unwrap_or(fallback)
        .join("fuvi-clan");

    fs::create_dir_all(&base_dir)
        .map_err(|e| format!("Impossible de creer le dossier app_data: {e}"))?;

    let default_downloads_dir = base_dir.join("downloads");
    let settings_file = base_dir.join("settings.json");
    let downloads_dir =
        load_downloads_dir_setting(&settings_file).unwrap_or_else(|| default_downloads_dir.clone());
    let deezer_arl_file = base_dir.join("deezer_arl.txt");
    let fuvi_cookies_file = base_dir.join("music.fuvi-clan.com_cookies.json");
    let soundcloud_cookies_file = base_dir.join("soundcloud.com_cookies.json");

    fs::create_dir_all(&downloads_dir)
        .map_err(|e| format!("Impossible de creer le dossier downloads: {e}"))?;

    Ok(AppPaths {
        base_dir,
        downloads_dir,
        default_downloads_dir,
        settings_file,
        deezer_arl_file,
        fuvi_cookies_file,
        soundcloud_cookies_file,
    })
}

pub fn load_downloads_dir_setting(settings_file: &Path) -> Option<PathBuf> {
    let raw = fs::read_to_string(settings_file).ok()?;
    let payload = serde_json::from_str::<Value>(&raw).ok()?;
    let path = payload.get("downloads_dir").map(value_to_string)?;
    if path.trim().is_empty() {
        return None;
    }
    Some(PathBuf::from(path))
}

pub fn save_downloads_dir_setting(
    settings_file: &Path,
    downloads_dir: &Path,
) -> Result<(), String> {
    if let Some(parent) = settings_file.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Impossible de creer le dossier de configuration: {e}"))?;
    }

    let payload = json!({
        "downloads_dir": downloads_dir.to_string_lossy(),
        "updated_at": now_epoch_seconds(),
    });

    let serialized = serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("Erreur de serialisation de la configuration: {e}"))?;
    fs::write(settings_file, format!("{serialized}\n"))
        .map_err(|e| format!("Impossible d'ecrire la configuration: {e}"))?;
    Ok(())
}

pub fn paths_snapshot(state: &State<AppState>) -> Result<AppPaths, String> {
    state
        .paths
        .lock()
        .map_err(|_| "Etat interne indisponible.".to_string())
        .map(|p| p.clone())
}

pub fn downloads_directory_response(paths: &AppPaths) -> DownloadsDirectoryResponse {
    DownloadsDirectoryResponse {
        path: paths.downloads_dir.to_string_lossy().to_string(),
        is_default: paths.downloads_dir == paths.default_downloads_dir,
    }
}
