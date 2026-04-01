use std::fs;
use std::process::Command;
use std::sync::Arc;
use std::thread;

use serde_json::Value;
use tauri::State;

use crate::config::{
    downloads_directory_response, paths_snapshot, save_downloads_dir_setting, AppState,
};
use crate::cookies::{all_cookies_status, cookie_status, normalize_cookies_payload, Provider};
use crate::deezer_arl::{delete_arl, load_arl, save_arl, DeezerArlClient};
use crate::jobs::run_job_action;
use crate::models::{
    CookieUploadResponse, CookiesStatusResponse, DeezerArlStatus, DownloadsDirectoryResponse, Job,
    JobsResponse, PlaylistSummary, PlaylistsResponse, SoundcloudStatus, SoundcloudStatusResponse,
    StartJobResponse,
};
use crate::services::fuvi::FuviService;
use crate::services::soundcloud::SoundcloudService;
use crate::utils::{api_error_message, resolve_downloads_dir};

#[tauri::command]
pub fn get_cookies_status(state: State<AppState>) -> Result<CookiesStatusResponse, String> {
    let paths = paths_snapshot(&state)?;
    Ok(CookiesStatusResponse {
        cookies: all_cookies_status(&paths),
    })
}

#[tauri::command]
pub fn upload_cookies_json(
    provider: String,
    content: String,
    state: State<AppState>,
) -> Result<CookieUploadResponse, String> {
    let paths = paths_snapshot(&state)?;
    let provider_enum = Provider::from_str(&provider)?;
    let path = provider_enum.file_path(&paths);

    let payload: Value = serde_json::from_str(&content)
        .map_err(|e| format!("JSON invalide: ligne {}, colonne {}.", e.line(), e.column()))?;
    let normalized = normalize_cookies_payload(payload, provider_enum.default_domain())?;

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Impossible de creer le dossier des cookies: {e}"))?;
    }

    let mut file = fs::File::create(path)
        .map_err(|e| format!("Impossible d'ecrire le fichier cookies: {e}"))?;

    use std::io::Write;
    let serialized = serde_json::to_string_pretty(&Value::Array(normalized))
        .map_err(|e| format!("Erreur de serialisation JSON: {e}"))?;
    file.write_all(serialized.as_bytes())
        .map_err(|e| format!("Impossible d'ecrire les cookies: {e}"))?;
    file.write_all(b"\n")
        .map_err(|e| format!("Impossible de finaliser le fichier cookies: {e}"))?;

    let status = cookie_status(provider_enum, &paths);
    Ok(CookieUploadResponse {
        ok: true,
        cookie: status,
    })
}

#[tauri::command]
pub fn disconnect_provider(provider: String, state: State<AppState>) -> Result<(), String> {
    let paths = paths_snapshot(&state)?;
    let provider_enum = Provider::from_str(&provider)?;
    let path = provider_enum.file_path(&paths);

    if path.exists() {
        fs::remove_file(path).map_err(|e| {
            format!(
                "Impossible de supprimer les cookies {}: {e}",
                provider_enum.as_str()
            )
        })?;
    }

    Ok(())
}

#[tauri::command]
pub fn get_deezer_playlists(state: State<AppState>) -> Result<PlaylistsResponse, String> {
    let paths = paths_snapshot(&state)?;
    let arl = load_arl(&paths)
        .ok_or_else(|| "ARL Deezer non configure.".to_string())?;
    let client = DeezerArlClient::open(&arl)?;
    let playlists = client.get_playlists()?;
    Ok(PlaylistsResponse {
        playlists: playlists
            .into_iter()
            .map(|p| PlaylistSummary {
                id: p.id,
                title: p.title,
                tracks: p.tracks,
            })
            .collect(),
    })
}

#[tauri::command]
pub fn save_deezer_arl(arl: String, state: State<AppState>) -> Result<DeezerArlStatus, String> {
    let paths = paths_snapshot(&state)?;
    let trimmed = arl.trim().to_string();

    if trimmed.is_empty() {
        return Err("ARL vide.".to_string());
    }

    match DeezerArlClient::open(&trimmed) {
        Ok(client) => {
            save_arl(&paths.deezer_arl_file, &trimmed)?;
            Ok(DeezerArlStatus {
                exists: true,
                valid: true,
                user_name: Some(client.user_name),
                is_free_account: Some(client.is_free_account),
                error: None,
            })
        }
        Err(e) => Ok(DeezerArlStatus {
            exists: false,
            valid: false,
            user_name: None,
            is_free_account: None,
            error: Some(e),
        }),
    }
}

#[tauri::command]
pub fn get_deezer_arl_status(state: State<AppState>) -> Result<DeezerArlStatus, String> {
    let paths = paths_snapshot(&state)?;
    let Some(arl) = load_arl(&paths) else {
        return Ok(DeezerArlStatus {
            exists: false,
            valid: false,
            user_name: None,
            is_free_account: None,
            error: None,
        });
    };

    match DeezerArlClient::open(&arl) {
        Ok(client) => Ok(DeezerArlStatus {
            exists: true,
            valid: true,
            user_name: Some(client.user_name),
            is_free_account: Some(client.is_free_account),
            error: None,
        }),
        Err(e) => Ok(DeezerArlStatus {
            exists: true,
            valid: false,
            user_name: None,
            is_free_account: None,
            error: Some(e),
        }),
    }
}

#[tauri::command]
pub fn delete_deezer_arl(state: State<AppState>) -> Result<(), String> {
    let paths = paths_snapshot(&state)?;
    delete_arl(&paths.deezer_arl_file)
}

#[tauri::command]
pub fn get_fuvi_playlists(state: State<AppState>) -> Result<PlaylistsResponse, String> {
    let paths = paths_snapshot(&state)?;
    let fuvi = FuviService::open(&paths)?;
    let playlists = fuvi.get_playlists()?;
    Ok(PlaylistsResponse {
        playlists: playlists
            .into_iter()
            .map(|p| PlaylistSummary {
                id: p.id,
                title: p.title,
                tracks: p.tracks,
            })
            .collect(),
    })
}

#[tauri::command]
pub fn get_downloads_directory(
    state: State<AppState>,
) -> Result<DownloadsDirectoryResponse, String> {
    let paths = paths_snapshot(&state)?;
    Ok(downloads_directory_response(&paths))
}

#[tauri::command]
pub fn set_downloads_directory(
    path: String,
    state: State<AppState>,
) -> Result<DownloadsDirectoryResponse, String> {
    let mut paths = state
        .paths
        .lock()
        .map_err(|_| "Etat interne indisponible.".to_string())?;

    let next_dir = resolve_downloads_dir(&path, &paths.default_downloads_dir);

    fs::create_dir_all(&next_dir)
        .map_err(|e| format!("Impossible de creer le dossier de telechargement: {e}"))?;

    save_downloads_dir_setting(&paths.settings_file, &next_dir)?;
    paths.downloads_dir = next_dir;

    Ok(downloads_directory_response(&paths))
}

#[tauri::command]
pub fn pick_downloads_directory() -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    {
        let script =
            r#"POSIX path of (choose folder with prompt "Choisir le dossier de telechargement")"#;
        let output = Command::new("osascript")
            .arg("-e")
            .arg(script)
            .output()
            .map_err(|e| format!("Impossible d'ouvrir le selecteur de dossier: {e}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            if stderr.contains("User canceled") || stderr.contains("(-128)") {
                return Ok(None);
            }
            return Err(format!(
                "Erreur pendant la selection du dossier: {}",
                stderr.trim()
            ));
        }

        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if path.is_empty() {
            Ok(None)
        } else {
            Ok(Some(path))
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        Err("Selection native de dossier non disponible sur cette plateforme.".to_string())
    }
}

#[tauri::command]
pub fn list_jobs(state: State<AppState>) -> Result<JobsResponse, String> {
    Ok(JobsResponse {
        jobs: state.jobs.list_summary(),
    })
}

#[tauri::command]
pub fn get_job(job_id: String, state: State<AppState>) -> Result<Job, String> {
    state
        .jobs
        .get(&job_id)
        .ok_or_else(|| "Job introuvable".to_string())
}

#[tauri::command]
pub fn start_job(
    action: String,
    payload: Value,
    state: State<AppState>,
) -> Result<StartJobResponse, String> {
    let job_id = state.jobs.create(&action);
    let jobs = Arc::clone(&state.jobs);
    let paths = paths_snapshot(&state)?;
    let action_copy = action.clone();
    let job_id_copy = job_id.clone();

    thread::spawn(move || {
        jobs.mark_running(&job_id_copy);

        let log = |message: &str| {
            jobs.append_log(&job_id_copy, message);
        };

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_job_action(&action_copy, &payload, &paths, &log)
        }));

        match result {
            Ok(Ok(value)) => {
                jobs.mark_done(&job_id_copy, value);
            }
            Ok(Err(err)) => {
                jobs.mark_error(&job_id_copy, api_error_message(&err));
            }
            Err(_) => {
                jobs.mark_error(
                    &job_id_copy,
                    "Erreur interne: panic pendant l'execution du job.".to_string(),
                );
            }
        }
    });

    Ok(StartJobResponse { job_id })
}

#[tauri::command]
pub fn get_soundcloud_status(state: State<AppState>) -> Result<SoundcloudStatusResponse, String> {
    let paths = paths_snapshot(&state)?;
    let cookie = cookie_status(Provider::Soundcloud, &paths);
    if !cookie.ready {
        return Ok(SoundcloudStatusResponse {
            status: SoundcloudStatus {
                connected: false,
                display_name: None,
            },
        });
    }

    let display_name = SoundcloudService::open(&paths)
        .and_then(|svc| svc.ensure_session_valid())
        .ok()
        .flatten();

    Ok(SoundcloudStatusResponse {
        status: SoundcloudStatus {
            connected: true,
            display_name,
        },
    })
}

#[tauri::command]
pub fn get_soundcloud_playlists(state: State<AppState>) -> Result<PlaylistsResponse, String> {
    let paths = paths_snapshot(&state)?;
    let soundcloud = SoundcloudService::open(&paths)?;
    let playlists = soundcloud.get_playlists()?;
    Ok(PlaylistsResponse { playlists })
}

#[tauri::command]
pub fn soundcloud_disconnect(state: State<AppState>) -> Result<(), String> {
    let paths = paths_snapshot(&state)?;
    if paths.soundcloud_cookies_file.exists() {
        fs::remove_file(&paths.soundcloud_cookies_file)
            .map_err(|e| format!("Impossible de supprimer les cookies SoundCloud: {e}"))?;
    }
    Ok(())
}
