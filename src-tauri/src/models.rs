use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Serialize)]
pub struct Job {
    pub id: String,
    pub action: String,
    pub status: String,
    pub created_at: f64,
    pub started_at: Option<f64>,
    pub finished_at: Option<f64>,
    pub logs: Vec<String>,
    pub result: Option<Value>,
    pub error: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct JobSummary {
    pub id: String,
    pub action: String,
    pub status: String,
    pub created_at: f64,
    pub started_at: Option<f64>,
    pub finished_at: Option<f64>,
    pub result: Option<Value>,
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct CookieStatus {
    pub provider: String,
    pub file_name: String,
    pub exists: bool,
    pub valid_json: bool,
    pub cookie_count: usize,
    pub size_bytes: u64,
    pub updated_at: Option<f64>,
    pub error: Option<String>,
    pub auth_valid: Option<bool>,
    pub auth_error: Option<String>,
    pub ready: bool,
}

#[derive(Serialize)]
pub struct CookiesStatusResponse {
    pub cookies: HashMap<String, CookieStatus>,
}

#[derive(Serialize)]
pub struct PlaylistSummary {
    pub id: String,
    pub title: String,
    pub tracks: usize,
}

#[derive(Serialize)]
pub struct PlaylistsResponse {
    pub playlists: Vec<PlaylistSummary>,
}

#[derive(Serialize)]
pub struct StartJobResponse {
    pub job_id: String,
}

#[derive(Serialize)]
pub struct JobsResponse {
    pub jobs: Vec<JobSummary>,
}

#[derive(Serialize)]
pub struct CookieUploadResponse {
    pub ok: bool,
    pub cookie: CookieStatus,
}

#[derive(Serialize)]
pub struct DownloadsDirectoryResponse {
    pub path: String,
    pub is_default: bool,
}

#[derive(Serialize)]
pub struct SoundcloudStatus {
    pub connected: bool,
    pub display_name: Option<String>,
}

#[derive(Serialize)]
pub struct SoundcloudStatusResponse {
    pub status: SoundcloudStatus,
}

#[derive(Serialize)]
pub struct DeezerArlStatus {
    pub exists: bool,
    pub valid: bool,
    pub user_name: Option<String>,
    pub is_free_account: Option<bool>,
    pub error: Option<String>,
}
