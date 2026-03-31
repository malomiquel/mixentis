use regex::Regex;
use reqwest::blocking::Client;
use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::{
    HeaderMap, HeaderValue, ACCEPT, CONTENT_TYPE, ORIGIN, REFERER, USER_AGENT,
};
use reqwest::Url;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{Manager, State};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
use uuid::Uuid;

const LOG_LIMIT: usize = 800;
const MAX_STORED_JOBS: usize = 120;
const MAX_LISTED_JOBS: usize = 30;
const DEEZER_GATEWAY_URL: &str = "https://www.deezer.com/ajax/gw-light.php";
const FUVI_BASE_URL: &str = "https://music.fuvi-clan.com";
const FUVI_EXTENDED_SUFFIX: &str = "Extended Mix By Fuvi Clan";
const REQUEST_TIMEOUT_SECONDS: u64 = 20;
const REQUEST_RETRIES: usize = 3;
const REQUEST_RETRY_BACKOFF_SECONDS: f64 = 0.7;

#[derive(Clone)]
struct AppPaths {
    base_dir: PathBuf,
    downloads_dir: PathBuf,
    default_downloads_dir: PathBuf,
    settings_file: PathBuf,
    deezer_cookies_file: PathBuf,
    fuvi_cookies_file: PathBuf,
}

struct AppState {
    jobs: Arc<JobStore>,
    paths: Mutex<AppPaths>,
}

#[derive(Clone, Serialize)]
struct Job {
    id: String,
    action: String,
    status: String,
    created_at: f64,
    started_at: Option<f64>,
    finished_at: Option<f64>,
    logs: Vec<String>,
    result: Option<Value>,
    error: Option<String>,
}

#[derive(Clone, Serialize)]
struct JobSummary {
    id: String,
    action: String,
    status: String,
    created_at: f64,
    started_at: Option<f64>,
    finished_at: Option<f64>,
    result: Option<Value>,
    error: Option<String>,
}

struct JobStore {
    jobs: Mutex<HashMap<String, Job>>,
}

impl JobStore {
    fn new() -> Self {
        Self {
            jobs: Mutex::new(HashMap::new()),
        }
    }

    fn create(&self, action: &str) -> String {
        let job_id = Uuid::new_v4().simple().to_string()[0..10].to_string();
        let mut jobs = self.jobs.lock().expect("job lock poisoned");
        jobs.insert(
            job_id.clone(),
            Job {
                id: job_id.clone(),
                action: action.to_string(),
                status: "queued".to_string(),
                created_at: now_epoch_seconds(),
                started_at: None,
                finished_at: None,
                logs: Vec::new(),
                result: None,
                error: None,
            },
        );

        if jobs.len() > MAX_STORED_JOBS {
            let mut finished: Vec<(String, f64)> = jobs
                .values()
                .filter(|job| job.status == "done" || job.status == "error")
                .map(|job| (job.id.clone(), job.created_at))
                .collect();
            finished.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

            let mut overflow = jobs.len().saturating_sub(MAX_STORED_JOBS);
            for (id, _) in finished {
                if overflow == 0 {
                    break;
                }
                if jobs.remove(&id).is_some() {
                    overflow = overflow.saturating_sub(1);
                }
            }
        }

        job_id
    }

    fn append_log(&self, job_id: &str, message: &str) {
        let mut jobs = self.jobs.lock().expect("job lock poisoned");
        if let Some(job) = jobs.get_mut(job_id) {
            let stamp = format_time_hms();
            job.logs.push(format!("{stamp} | {message}"));
            if job.logs.len() > LOG_LIMIT {
                let drain = job.logs.len() - LOG_LIMIT;
                job.logs.drain(0..drain);
            }
        }
    }

    fn mark_running(&self, job_id: &str) {
        let mut jobs = self.jobs.lock().expect("job lock poisoned");
        if let Some(job) = jobs.get_mut(job_id) {
            job.status = "running".to_string();
            job.started_at = Some(now_epoch_seconds());
        }
    }

    fn mark_done(&self, job_id: &str, result: Value) {
        let mut jobs = self.jobs.lock().expect("job lock poisoned");
        if let Some(job) = jobs.get_mut(job_id) {
            job.status = "done".to_string();
            job.result = Some(result);
            job.finished_at = Some(now_epoch_seconds());
        }
    }

    fn mark_error(&self, job_id: &str, error: String) {
        let mut jobs = self.jobs.lock().expect("job lock poisoned");
        if let Some(job) = jobs.get_mut(job_id) {
            job.status = "error".to_string();
            job.error = Some(error);
            job.finished_at = Some(now_epoch_seconds());
        }
    }

    fn get(&self, job_id: &str) -> Option<Job> {
        let jobs = self.jobs.lock().expect("job lock poisoned");
        jobs.get(job_id).cloned()
    }

    fn list_summary(&self) -> Vec<JobSummary> {
        let jobs = self.jobs.lock().expect("job lock poisoned");
        let mut out: Vec<JobSummary> = jobs
            .values()
            .map(|job| JobSummary {
                id: job.id.clone(),
                action: job.action.clone(),
                status: job.status.clone(),
                created_at: job.created_at,
                started_at: job.started_at,
                finished_at: job.finished_at,
                result: job.result.clone(),
                error: job.error.clone(),
            })
            .collect();

        out.sort_by(|a, b| {
            b.created_at
                .partial_cmp(&a.created_at)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        out.truncate(MAX_LISTED_JOBS);
        out
    }
}

#[derive(Clone, Copy)]
enum Provider {
    Deezer,
    Fuvi,
}

impl Provider {
    fn from_str(raw: &str) -> Result<Self, String> {
        match raw.trim().to_lowercase().as_str() {
            "deezer" => Ok(Self::Deezer),
            "fuvi" => Ok(Self::Fuvi),
            _ => Err(format!("Provider cookies inconnu: {raw}")),
        }
    }

    fn as_str(&self) -> &'static str {
        match self {
            Self::Deezer => "deezer",
            Self::Fuvi => "fuvi",
        }
    }

    fn default_domain(&self) -> &'static str {
        match self {
            Self::Deezer => ".deezer.com",
            Self::Fuvi => "music.fuvi-clan.com",
        }
    }

    fn file_path<'a>(&self, paths: &'a AppPaths) -> &'a Path {
        match self {
            Self::Deezer => &paths.deezer_cookies_file,
            Self::Fuvi => &paths.fuvi_cookies_file,
        }
    }
}

#[derive(Clone)]
struct CookieEntry {
    name: String,
    value: String,
    domain: String,
}

#[derive(Serialize)]
struct CookieStatus {
    provider: String,
    file_name: String,
    exists: bool,
    valid_json: bool,
    cookie_count: usize,
    size_bytes: u64,
    updated_at: Option<f64>,
    error: Option<String>,
    auth_valid: Option<bool>,
    auth_error: Option<String>,
    ready: bool,
}

#[derive(Serialize)]
struct CookiesStatusResponse {
    cookies: HashMap<String, CookieStatus>,
}

#[derive(Serialize)]
struct PlaylistsResponse {
    playlists: Vec<PlaylistSummary>,
}

#[derive(Serialize)]
struct PlaylistSummary {
    id: String,
    title: String,
    tracks: usize,
}

#[derive(Serialize)]
struct StartJobResponse {
    job_id: String,
}

#[derive(Serialize)]
struct JobsResponse {
    jobs: Vec<JobSummary>,
}

#[derive(Serialize)]
struct CookieUploadResponse {
    ok: bool,
    cookie: CookieStatus,
}

#[derive(Serialize)]
struct DownloadsDirectoryResponse {
    path: String,
    is_default: bool,
}

#[derive(Clone)]
struct DeezerPlaylist {
    id: String,
    title: String,
    tracks: usize,
}

#[derive(Clone)]
struct DeezerTrackWithYear {
    id: i64,
    year: String,
}

#[derive(Clone)]
struct DeezerSplitTarget {
    key: String,
    title: String,
    tracks: usize,
    track_ids: Vec<i64>,
    exists: bool,
    playlist_id: Option<String>,
}

#[derive(Clone)]
struct DeezerSplitPlan {
    source: String,
    mode: String,
    total_tracks: usize,
    groups: usize,
    unknown_count: usize,
    existing_playlists_total: usize,
    new_playlists_needed: usize,
    targets: Vec<DeezerSplitTarget>,
}

#[derive(Clone, Serialize)]
struct DeezerDeleteTarget {
    id: String,
    title: String,
    tracks: usize,
}

#[derive(Clone)]
struct DeezerDeletePlan {
    total_playlists: usize,
    selected_count: usize,
    targets: Vec<DeezerDeleteTarget>,
    missing_ids: Vec<String>,
}

struct DeezerService {
    client: Client,
    token_cache: Option<String>,
}

impl DeezerService {
    fn open(paths: &AppPaths) -> Result<Self, String> {
        let mut headers = HeaderMap::new();
        headers.insert(
            USER_AGENT,
            header_value(
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36",
            )?,
        );
        headers.insert(ACCEPT, header_value("application/json, text/plain, */*")?);
        headers.insert(CONTENT_TYPE, header_value("application/json")?);
        headers.insert(REFERER, header_value("https://www.deezer.com/")?);
        headers.insert(ORIGIN, header_value("https://www.deezer.com")?);

        let client = client_with_cookies(
            &paths.deezer_cookies_file,
            Provider::Deezer.default_domain(),
            headers,
        )?;

        Ok(Self {
            client,
            token_cache: None,
        })
    }

    fn ensure_session_valid(&mut self) -> Result<i64, String> {
        let (user_id, check_form) = self.get_user_data()?;
        if !check_form.is_empty() {
            self.token_cache = Some(check_form);
        }

        if user_id <= 0 {
            return Err("user_id=0 -- cookies Deezer expires ?".to_string());
        }

        Ok(user_id)
    }

    fn gateway_post(
        &self,
        params: Option<&[(String, String)]>,
        payload: &Value,
    ) -> Result<reqwest::blocking::Response, String> {
        let mut last_error: Option<String> = None;

        for attempt in 1..=REQUEST_RETRIES {
            let mut req = self.client.post(DEEZER_GATEWAY_URL);
            if let Some(params_ref) = params {
                req = req.query(params_ref);
            }

            match req.json(payload).send() {
                Ok(resp) => return Ok(resp),
                Err(err) => {
                    last_error = Some(map_reqwest_error(&err));
                    if attempt < REQUEST_RETRIES {
                        let backoff = REQUEST_RETRY_BACKOFF_SECONDS * attempt as f64;
                        thread::sleep(Duration::from_secs_f64(backoff));
                    }
                }
            }
        }

        Err(last_error.unwrap_or_else(|| {
            "Connexion Deezer interrompue pendant la requete API. Reessaie dans quelques secondes."
                .to_string()
        }))
    }

    fn parse_gateway_json(
        &self,
        response: reqwest::blocking::Response,
        context: &str,
    ) -> Result<Value, String> {
        let status = response.status();
        let text = response
            .text()
            .map_err(|err| format!("Erreur de lecture HTTP ({context}): {}", map_reqwest_error(&err)))?;
        let parsed: Value = serde_json::from_str(&text).map_err(|_| {
            format!(
                "Reponse Deezer invalide pendant {context} (HTTP {}).",
                status.as_u16()
            )
        })?;

        if !parsed.is_object() {
            return Err(format!("Reponse Deezer inattendue pendant {context}."));
        }

        Ok(parsed)
    }

    fn get_user_data(&mut self) -> Result<(i64, String), String> {
        let response = self.gateway_post(
            None,
            &json!({
                "method": "deezer.getUserData",
                "params": {},
                "id": 1,
                "api_version": "1.0",
                "api_token": "null"
            }),
        )?;

        let status = response.status();
        if !status.is_success() {
            return Err(format!(
                "Erreur Deezer deezer.getUserData (HTTP {}).",
                status.as_u16()
            ));
        }

        let payload = self.parse_gateway_json(response, "deezer.getUserData")?;
        let user_id = payload
            .pointer("/results/USER/USER_ID")
            .map(value_to_i64)
            .unwrap_or(0);
        let check_form = payload
            .pointer("/results/checkForm")
            .map(value_to_string)
            .unwrap_or_default();

        Ok((user_id, check_form))
    }

    fn get_token(&mut self) -> Result<String, String> {
        if let Some(token) = &self.token_cache {
            return Ok(token.clone());
        }

        let (_, check_form) = self.get_user_data()?;
        if check_form.is_empty() {
            return Err("Token Deezer introuvable (checkForm vide).".to_string());
        }

        self.token_cache = Some(check_form.clone());
        Ok(check_form)
    }

    fn api(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let token = self.get_token()?;
        let query = vec![
            ("method".to_string(), method.to_string()),
            ("api_version".to_string(), "1.0".to_string()),
            ("api_token".to_string(), token),
            ("input".to_string(), "3".to_string()),
        ];

        let response = self.gateway_post(Some(&query), &params)?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("Erreur API Deezer {method} (HTTP {}).", status.as_u16()));
        }

        let payload = self.parse_gateway_json(response, method)?;
        if let Some(error) = payload.get("error").filter(|value| json_truthy(value)) {
            let quota_error = error
                .get("QUOTA_ERROR")
                .map(value_to_string)
                .unwrap_or_default();
            if quota_error.to_lowercase().contains("playlist_create") {
                return Err(format!(
                    "Quota Deezer atteint pour playlist.create ({quota_error})"
                ));
            }
            return Err(format!("Erreur API Deezer: {}", compact_json(error)));
        }

        Ok(payload.get("results").cloned().unwrap_or(payload))
    }

    fn get_playlists(&mut self) -> Result<Vec<DeezerPlaylist>, String> {
        let user_id = self.ensure_session_valid()?;
        let result = self.api(
            "deezer.pageProfile",
            json!({
                "nb": 200,
                "tab": "playlists",
                "user_id": user_id,
            }),
        )?;

        let data = result
            .pointer("/TAB/playlists/data")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut playlists = Vec::with_capacity(data.len());
        for item in data {
            let id = item.get("PLAYLIST_ID").map(value_to_string).unwrap_or_default();
            if id.is_empty() {
                continue;
            }

            playlists.push(DeezerPlaylist {
                id,
                title: item
                    .get("TITLE")
                    .map(value_to_string)
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or_else(|| "Sans titre".to_string()),
                tracks: item
                    .get("NB_SONG")
                    .map(value_to_i64)
                    .unwrap_or(0)
                    .max(0) as usize,
            });
        }

        playlists.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        Ok(playlists)
    }

    fn find_playlist<'a>(playlists: &'a [DeezerPlaylist], playlist_id: &str) -> Option<&'a DeezerPlaylist> {
        playlists
            .iter()
            .find(|playlist| playlist.id.trim() == playlist_id.trim())
    }

    fn get_playlist_songs(&mut self, playlist_id: &str) -> Result<Vec<Value>, String> {
        let mut songs: Vec<Value> = Vec::new();
        let mut offset = 0;
        let limit = 50;

        loop {
            let result = self.api(
                "deezer.pagePlaylist",
                json!({
                    "playlist_id": playlist_id.parse::<i64>().unwrap_or(0),
                    "lang": "fr",
                    "nb": limit,
                    "start": offset,
                    "tab": 0,
                    "tags": true,
                    "header": true
                }),
            )?;

            let song_data = result
                .pointer("/SONGS/data")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let total = result
                .pointer("/SONGS/total")
                .map(value_to_i64)
                .unwrap_or(0)
                .max(0) as usize;

            if song_data.is_empty() {
                break;
            }

            let current_len = song_data.len();
            songs.extend(song_data);
            offset += current_len;

            if offset >= total {
                break;
            }

            thread::sleep(Duration::from_millis(200));
        }

        Ok(songs)
    }

    fn get_track_pairs(&mut self, playlist_id: &str) -> Result<Vec<(String, String)>, String> {
        let mut pairs = Vec::new();
        for song in self.get_playlist_songs(playlist_id)? {
            let title = song
                .get("SNG_TITLE")
                .map(value_to_string)
                .unwrap_or_default()
                .trim()
                .to_string();
            let artist = song
                .get("ART_NAME")
                .map(value_to_string)
                .unwrap_or_default()
                .trim()
                .to_string();
            if !title.is_empty() && !artist.is_empty() {
                pairs.push((title, artist));
            }
        }
        Ok(pairs)
    }

    fn get_tracks_with_year(&mut self, playlist_id: &str) -> Result<Vec<DeezerTrackWithYear>, String> {
        let mut raw_tracks: Vec<(i64, String, String)> = Vec::new();
        for song in self.get_playlist_songs(playlist_id)? {
            let id = song.get("SNG_ID").map(value_to_i64).unwrap_or(0);
            if id <= 0 {
                continue;
            }
            raw_tracks.push((
                id,
                song.get("SNG_TITLE")
                    .map(value_to_string)
                    .unwrap_or_default(),
                song.get("ART_NAME").map(value_to_string).unwrap_or_default(),
            ));
        }

        let mut dates: HashMap<i64, String> = HashMap::new();
        let ids: Vec<i64> = raw_tracks.iter().map(|(id, _, _)| *id).collect();
        for chunk in ids.chunks(50) {
            let result = self.api(
                "song.getListData",
                json!({
                    "sng_ids": chunk,
                }),
            )?;

            let data = result
                .get("data")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            for song in data {
                let sid = song.get("SNG_ID").map(value_to_i64).unwrap_or(0);
                if sid <= 0 {
                    continue;
                }

                let physical = song
                    .get("PHYSICAL_RELEASE_DATE")
                    .map(value_to_string)
                    .unwrap_or_default();
                let digital = song
                    .get("DIGITAL_RELEASE_DATE")
                    .map(value_to_string)
                    .unwrap_or_default();
                let year = extract_year(if !physical.is_empty() { &physical } else { &digital });
                dates.insert(sid, year);
            }

            thread::sleep(Duration::from_millis(200));
        }

        let tracks = raw_tracks
            .into_iter()
            .map(|(id, _title, _artist)| DeezerTrackWithYear {
                id,
                year: dates
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| "Inconnue".to_string()),
            })
            .collect();

        Ok(tracks)
    }

    fn create_playlist(&mut self, title: &str) -> Result<String, String> {
        let result = self.api(
            "playlist.create",
            json!({
                "title": title,
                "description": "",
                "songs": [],
                "status": 0,
            }),
        )?;
        let playlist_id = value_to_string(&result);
        if playlist_id.trim().is_empty() {
            return Err("Deezer n'a pas retourne l'identifiant de la playlist creee.".to_string());
        }
        Ok(playlist_id)
    }

    fn delete_playlist(&mut self, playlist_id: &str) -> Result<bool, String> {
        let result = self.api(
            "playlist.delete",
            json!({
                "playlist_id": playlist_id.parse::<i64>().unwrap_or(0)
            }),
        )?;

        if let Some(boolean) = result.as_bool() {
            return Ok(boolean);
        }

        if result.is_number() || result.is_string() {
            let normalized = value_to_string(&result).to_lowercase();
            return Ok(!normalized.trim().is_empty() && normalized != "0" && normalized != "false");
        }

        Ok(true)
    }

    fn add_tracks_to_playlist(&mut self, playlist_id: &str, track_ids: &[i64]) -> Result<(), String> {
        for chunk in track_ids.chunks(50) {
            let songs: Vec<Value> = chunk.iter().map(|track_id| json!([track_id, 0])).collect();
            self.api(
                "playlist.addSongs",
                json!({
                    "playlist_id": playlist_id.parse::<i64>().unwrap_or(0),
                    "songs": songs,
                }),
            )?;
            thread::sleep(Duration::from_millis(200));
        }

        Ok(())
    }

    fn build_delete_plan(
        playlists: &[DeezerPlaylist],
        playlist_ids: &[String],
    ) -> DeezerDeletePlan {
        let mut normalized_ids: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for raw_id in playlist_ids {
            let playlist_id = raw_id.trim().to_string();
            if playlist_id.is_empty() || seen.contains(&playlist_id) {
                continue;
            }
            seen.insert(playlist_id.clone());
            normalized_ids.push(playlist_id);
        }

        let mut by_id: HashMap<String, &DeezerPlaylist> = HashMap::new();
        for playlist in playlists {
            by_id.insert(playlist.id.clone(), playlist);
        }

        let mut targets: Vec<DeezerDeleteTarget> = Vec::new();
        let mut missing_ids: Vec<String> = Vec::new();
        for playlist_id in normalized_ids {
            if let Some(playlist) = by_id.get(&playlist_id) {
                targets.push(DeezerDeleteTarget {
                    id: playlist.id.clone(),
                    title: playlist.title.clone(),
                    tracks: playlist.tracks,
                });
            } else {
                missing_ids.push(playlist_id);
            }
        }

        DeezerDeletePlan {
            total_playlists: playlists.len(),
            selected_count: targets.len() + missing_ids.len(),
            targets,
            missing_ids,
        }
    }

    fn apply_delete_plan(
        &mut self,
        plan: &DeezerDeletePlan,
        log: &dyn Fn(&str),
    ) -> Value {
        let mut deleted: Vec<Value> = Vec::new();
        let mut failed: Vec<Value> = Vec::new();

        for (index, target) in plan.targets.iter().enumerate() {
            let title = target.title.clone();
            let playlist_id = target.id.clone();
            match self.delete_playlist(&playlist_id) {
                Ok(true) => {
                    deleted.push(json!({
                        "id": playlist_id,
                        "title": title,
                    }));
                    log(&format!(
                        "[{}/{}] Supprimee: {} ({})",
                        index + 1,
                        plan.targets.len(),
                        title,
                        target.id
                    ));
                }
                Ok(false) => {
                    failed.push(json!({
                        "id": playlist_id,
                        "title": title,
                        "error": "Suppression refusee par Deezer.",
                    }));
                    log(&format!(
                        "[{}/{}] Echec suppression: {} ({})",
                        index + 1,
                        plan.targets.len(),
                        title,
                        target.id
                    ));
                }
                Err(err) => {
                    failed.push(json!({
                        "id": playlist_id,
                        "title": title,
                        "error": err,
                    }));
                    log(&format!(
                        "[{}/{}] Echec suppression: {} ({}) -> {}",
                        index + 1,
                        plan.targets.len(),
                        title,
                        target.id,
                        err
                    ));
                }
            }

            thread::sleep(Duration::from_millis(100));
        }

        json!({
            "total_playlists": plan.total_playlists,
            "selected_count": plan.selected_count,
            "missing_ids": plan.missing_ids,
            "deleted": deleted,
            "failed": failed,
        })
    }

    fn build_split_plan(
        &mut self,
        playlist_id: &str,
        source_title: &str,
        prefix: &str,
        by_decade: bool,
    ) -> Result<DeezerSplitPlan, String> {
        let tracks = self.get_tracks_with_year(playlist_id)?;
        if tracks.is_empty() {
            return Err("Aucun titre recupere".to_string());
        }

        let mut groups: HashMap<String, Vec<DeezerTrackWithYear>> = HashMap::new();
        let mut unknown_count: usize = 0;

        for track in tracks {
            if track.year == "Inconnue" {
                unknown_count += 1;
                continue;
            }

            let key = if by_decade {
                let year_num = track.year.parse::<i32>().unwrap_or(0);
                format!("{:02}s", ((year_num / 10 * 10) % 100).max(0))
            } else {
                track.year.clone()
            };

            groups.entry(key).or_default().push(track);
        }

        if groups.is_empty() {
            return Err("Aucune annee exploitable pour creer des playlists".to_string());
        }

        let mut existing: HashMap<String, String> = HashMap::new();
        for playlist in self.get_playlists()? {
            if !playlist.title.trim().is_empty() {
                existing.insert(playlist.title.clone(), playlist.id.clone());
            }
        }

        let mut keys: Vec<String> = groups.keys().cloned().collect();
        keys.sort();

        let mut targets: Vec<DeezerSplitTarget> = Vec::new();
        for key in keys {
            let target_title = format!("{} {}", prefix, key);
            let source_tracks = groups.get(&key).cloned().unwrap_or_default();
            let ids: Vec<i64> = source_tracks.iter().map(|track| track.id).collect();
            let existing_id = existing.get(&target_title).cloned();

            targets.push(DeezerSplitTarget {
                key,
                title: target_title,
                tracks: ids.len(),
                track_ids: ids,
                exists: existing_id.is_some(),
                playlist_id: existing_id,
            });
        }

        let groups_count = targets.len();
        let new_playlists_needed = targets.iter().filter(|target| !target.exists).count();

        Ok(DeezerSplitPlan {
            source: source_title.to_string(),
            mode: if by_decade {
                "decade".to_string()
            } else {
                "year".to_string()
            },
            total_tracks: targets.iter().map(|target| target.tracks).sum::<usize>() + unknown_count,
            groups: groups_count,
            unknown_count,
            existing_playlists_total: existing.len(),
            new_playlists_needed,
            targets,
        })
    }

    fn split_plan_overview(plan: &DeezerSplitPlan) -> Value {
        let targets: Vec<Value> = plan
            .targets
            .iter()
            .map(|target| {
                json!({
                    "title": target.title,
                    "tracks": target.tracks,
                    "exists": target.exists,
                    "playlist_id": target.playlist_id,
                })
            })
            .collect();

        json!({
            "source": plan.source,
            "mode": plan.mode,
            "total_tracks": plan.total_tracks,
            "groups": plan.groups,
            "unknown_count": plan.unknown_count,
            "existing_playlists_total": plan.existing_playlists_total,
            "new_playlists_needed": plan.new_playlists_needed,
            "targets": targets,
        })
    }

    fn apply_split_plan(&mut self, plan: &mut DeezerSplitPlan, log: &dyn Fn(&str)) -> Value {
        let mut created_titles: Vec<String> = Vec::new();
        let mut reused_titles: Vec<String> = Vec::new();
        let mut updated: Vec<Value> = Vec::new();
        let mut skipped_due_quota: Vec<Value> = Vec::new();
        let mut quota_exceeded = false;
        let mut quota_message = String::new();

        for target in &mut plan.targets {
            let title = target.title.clone();
            let track_ids = target.track_ids.clone();
            let mut playlist_id = target.playlist_id.clone();

            if let Some(existing) = &playlist_id {
                reused_titles.push(title.clone());
                log(&format!("Playlist existante: {} ({existing})", title));
            } else if quota_exceeded {
                skipped_due_quota.push(json!({
                    "title": title,
                    "tracks": track_ids.len(),
                }));
                log(&format!("Playlist non creee (quota atteint): {}", title));
                continue;
            } else {
                match self.create_playlist(&title) {
                    Ok(created_id) => {
                        playlist_id = Some(created_id.clone());
                        target.playlist_id = Some(created_id);
                        created_titles.push(title.clone());
                        log(&format!("Playlist creee: {}", title));
                    }
                    Err(err) => {
                        if err.to_lowercase().contains("quota deezer")
                            || err.to_lowercase().contains("playlist.create")
                        {
                            quota_exceeded = true;
                            quota_message = err;
                            skipped_due_quota.push(json!({
                                "title": title,
                                "tracks": track_ids.len(),
                            }));
                            log(&format!("Quota Deezer atteint. Creation stoppee: {}", title));
                            continue;
                        }

                        skipped_due_quota.push(json!({
                            "title": title,
                            "tracks": track_ids.len(),
                            "error": err,
                        }));
                        log(&format!("Erreur creation playlist {}: {}", title, err));
                        continue;
                    }
                }
            }

            if let Some(target_id) = playlist_id {
                match self.add_tracks_to_playlist(&target_id, &track_ids) {
                    Ok(()) => {
                        log(&format!("{} titres ajoutes dans '{}'", track_ids.len(), title));
                        updated.push(json!({
                            "title": title,
                            "tracks": track_ids.len(),
                        }));
                    }
                    Err(err) => {
                        log(&format!("Erreur ajout titres dans '{}': {}", title, err));
                    }
                }
            }

            thread::sleep(Duration::from_millis(100));
        }

        json!({
            "source": plan.source,
            "mode": plan.mode,
            "groups": plan.groups,
            "unknown_count": plan.unknown_count,
            "created": created_titles,
            "reused": reused_titles,
            "updated": updated,
            "quota_exceeded": quota_exceeded,
            "quota_message": quota_message,
            "skipped_due_quota": skipped_due_quota,
        })
    }
}

#[derive(Clone)]
struct FuviPlaylist {
    id: String,
    title: String,
    tracks: usize,
    raw: Value,
}

#[derive(Clone)]
struct FuviExtendedEntry {
    index: usize,
    artist: String,
    track_name: String,
    status: String,
    track_id: Option<i64>,
    fulltitle: Option<String>,
    error: Option<String>,
}

#[derive(Clone)]
struct FuviExtendedPlan {
    playlist: String,
    playlist_id: Option<String>,
    source_tracks: usize,
    addable: usize,
    already_present: usize,
    not_found: usize,
    errors: usize,
    entries: Vec<FuviExtendedEntry>,
}

struct FuviService {
    client: Client,
    jar: Arc<Jar>,
    base_url: Url,
}

impl FuviService {
    fn open(paths: &AppPaths) -> Result<Self, String> {
        let mut headers = HeaderMap::new();
        headers.insert(
            USER_AGENT,
            header_value(
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36",
            )?,
        );
        headers.insert(REFERER, header_value("https://music.fuvi-clan.com/music")?);
        headers.insert(ORIGIN, header_value("https://music.fuvi-clan.com")?);
        headers.insert("X-Requested-With", header_value("XMLHttpRequest")?);

        let (client, jar) = client_and_jar_with_cookies(
            &paths.fuvi_cookies_file,
            Provider::Fuvi.default_domain(),
            headers,
        )?;

        Ok(Self {
            client,
            jar,
            base_url: Url::parse(FUVI_BASE_URL).map_err(|err| err.to_string())?,
        })
    }

    fn with_xsrf<'a>(
        &'a self,
        request: reqwest::blocking::RequestBuilder,
    ) -> reqwest::blocking::RequestBuilder {
        if let Some(cookie_header) = self.jar.cookies(&self.base_url) {
            if let Ok(cookies) = cookie_header.to_str() {
                for part in cookies.split(';') {
                    let mut pieces = part.trim().splitn(2, '=');
                    let key = pieces.next().unwrap_or("").trim();
                    let raw_value = pieces.next().unwrap_or("").trim();
                    if key == "XSRF-TOKEN" {
                        let decoded = urlencoding::decode(raw_value)
                            .map(|value| value.into_owned())
                            .unwrap_or_else(|_| raw_value.to_string());
                        if let Ok(header) = HeaderValue::from_str(&decoded) {
                            return request.header("X-XSRF-TOKEN", header);
                        }
                    }
                }
            }
        }

        request
    }

    fn get_playlists(&self) -> Result<Vec<FuviPlaylist>, String> {
        let response = self
            .client
            .get(format!("{FUVI_BASE_URL}/downloadlist/all"))
            .header(ACCEPT, "application/json")
            .send()
            .map_err(|err| map_reqwest_error(&err))?;

        let status = response.status();
        if !status.is_success() {
            return Err(format!(
                "Erreur Fuvi /downloadlist/all (HTTP {}).",
                status.as_u16()
            ));
        }

        let payload: Value = response
            .json()
            .map_err(|_| "Reponse Fuvi invalide sur /downloadlist/all.".to_string())?;

        let raw = if payload.is_array() {
            payload.as_array().cloned().unwrap_or_default()
        } else {
            payload
                .get("data")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };

        let mut playlists = Vec::new();
        for playlist in raw {
            let id = playlist.get("id").map(value_to_string).unwrap_or_default();
            if id.is_empty() {
                continue;
            }

            let tracks = playlist
                .get("downloads")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0);

            playlists.push(FuviPlaylist {
                id,
                title: playlist
                    .get("title")
                    .map(value_to_string)
                    .filter(|title| !title.trim().is_empty())
                    .unwrap_or_else(|| "Sans titre".to_string()),
                tracks,
                raw: playlist,
            });
        }

        playlists.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        Ok(playlists)
    }

    fn ensure_session_valid(&self) -> Result<usize, String> {
        self.get_playlists().map(|playlists| playlists.len())
    }

    fn find_playlist<'a>(playlists: &'a [FuviPlaylist], playlist_id: &str) -> Option<&'a FuviPlaylist> {
        playlists
            .iter()
            .find(|playlist| playlist.id.trim() == playlist_id.trim())
    }

    fn create_playlist(&self, name: &str) -> Result<bool, String> {
        let request = self
            .client
            .post(format!("{FUVI_BASE_URL}/downloadlist/add/list"))
            .header(ACCEPT, "application/json")
            .header(CONTENT_TYPE, "application/json")
            .json(&json!({
                "list_name": name,
                "public": false,
            }));

        let response = self
            .with_xsrf(request)
            .send()
            .map_err(|err| map_reqwest_error(&err))?;

        Ok(response.status().is_success())
    }

    fn get_download_url(&self, track_id: i64, fmt: &str) -> Result<Value, String> {
        let request = self
            .client
            .get(format!("{FUVI_BASE_URL}/download/{fmt}/{track_id}"))
            .header(ACCEPT, "application/json");
        let response = self
            .with_xsrf(request)
            .send()
            .map_err(|err| map_reqwest_error(&err))?;

        let status = response.status();
        if !status.is_success() {
            return Err(format!(
                "Erreur Fuvi /download/{fmt}/{track_id} (HTTP {}).",
                status.as_u16()
            ));
        }

        response
            .json::<Value>()
            .map_err(|_| "Reponse Fuvi invalide pour get_download_url.".to_string())
    }

    fn build_search_body(query: &str, size: usize) -> String {
        let index_line = json!({"index": "production_downloads"});
        let query_line = json!({
            "query": {
                "bool": {
                    "filter": [],
                    "must": {
                        "bool": {
                            "should": [
                                {
                                    "bool": {
                                        "should": [
                                            {
                                                "multi_match": {
                                                    "query": query,
                                                    "fields": ["fulltitle.keyword", "artists.name.keyword^50"],
                                                    "fuzziness": "AUTO:4,8"
                                                }
                                            },
                                            {
                                                "multi_match": {
                                                    "query": query,
                                                    "fields": ["fulltitle.keyword", "artists.name.keyword^25"],
                                                    "type": "bool_prefix"
                                                }
                                            }
                                        ]
                                    }
                                },
                                {
                                    "multi_match": {
                                        "query": query,
                                        "type": "phrase",
                                        "fields": ["fulltitle.keyword", "artists.name.keyword^100"]
                                    }
                                }
                            ]
                        }
                    }
                }
            },
            "size": size,
            "from": 0,
            "_source": {"includes": ["fulltitle", "bpm", "key", "slug"]},
            "sort": {"_score": "desc"}
        });

        format!("{}\n{}\n", index_line, query_line)
    }

    fn normalize(value: &str) -> String {
        let lower = value.to_lowercase();
        let mut cleaned = String::new();
        for c in lower.nfd() {
            if is_combining_mark(c) {
                continue;
            }
            if c.is_alphanumeric() || c.is_whitespace() {
                cleaned.push(c);
            } else {
                cleaned.push(' ');
            }
        }
        cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn is_good_match(fulltitle: &str, track_name: &str, artist: &str) -> bool {
        let norm_full = Self::normalize(fulltitle);

        let artist_words: Vec<String> = Self::normalize(artist)
            .split_whitespace()
            .filter(|word| word.len() > 2)
            .map(|word| word.to_string())
            .collect();
        if !artist_words.is_empty() && !artist_words.iter().any(|word| norm_full.contains(word)) {
            return false;
        }

        let cleaned_title = Regex::new(r"\(.*?\)|\[.*?\]")
            .map(|regexp| regexp.replace_all(track_name, "").to_string())
            .unwrap_or_else(|_| track_name.to_string());
        let main_track = if cleaned_title.trim().is_empty() {
            track_name
        } else {
            cleaned_title.trim()
        };

        let track_words: Vec<String> = Self::normalize(main_track)
            .split_whitespace()
            .filter(|word| word.len() > 2 || word.chars().all(|char| char.is_ascii_digit()))
            .map(|word| word.to_string())
            .collect();

        if track_words.is_empty() {
            return true;
        }

        track_words.iter().all(|word| norm_full.contains(word))
    }

    fn find_extended_track(
        &self,
        track_name: &str,
        artist: &str,
    ) -> Result<Option<(i64, String)>, String> {
        let query = format!("{track_name} {artist} {FUVI_EXTENDED_SUFFIX}");
        let body = Self::build_search_body(&query, 10);

        let response = self
            .client
            .post(format!("{FUVI_BASE_URL}/api/_msearch"))
            .header(CONTENT_TYPE, "application/x-ndjson")
            .header(ACCEPT, "application/json")
            .body(body.into_bytes())
            .send()
            .map_err(|err| map_reqwest_error(&err))?;

        let status = response.status();
        if !status.is_success() {
            return Err(format!(
                "Erreur Fuvi /api/_msearch (HTTP {}).",
                status.as_u16()
            ));
        }

        let payload: Value = response
            .json()
            .map_err(|_| "Reponse invalide de /api/_msearch.".to_string())?;

        let hits = payload
            .pointer("/responses/0/hits/hits")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        for hit in hits {
            let title = hit
                .pointer("/_source/fulltitle")
                .map(value_to_string)
                .unwrap_or_default();
            if !title.to_lowercase().contains(&FUVI_EXTENDED_SUFFIX.to_lowercase()) {
                continue;
            }
            if !Self::is_good_match(&title, track_name, artist) {
                continue;
            }

            let track_id = hit.get("_id").map(value_to_i64).unwrap_or(0);
            if track_id > 0 {
                return Ok(Some((track_id, title)));
            }
        }

        Ok(None)
    }

    fn add_track_to_playlist(&self, list_id: i64, track_id: i64) -> Result<(bool, String), String> {
        let request = self
            .client
            .post(format!("{FUVI_BASE_URL}/downloadlist/add/track"))
            .header(ACCEPT, "application/json")
            .header(CONTENT_TYPE, "application/json")
            .json(&json!({
                "id": list_id,
                "track": track_id,
            }));

        let response = self
            .with_xsrf(request)
            .send()
            .map_err(|err| map_reqwest_error(&err))?;

        let status = response.status();
        let payload = response.json::<Value>().unwrap_or_else(|_| {
            json!({
                "success": false,
                "message": format!("HTTP {}", status.as_u16()),
            })
        });

        if payload
            .get("success")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            return Ok((true, "ok".to_string()));
        }

        let message = payload
            .get("message")
            .map(value_to_string)
            .unwrap_or_else(|| compact_json(&payload));
        let lower = message.to_lowercase();
        if lower.contains("already") || compact_json(&payload).to_lowercase().contains("alreadyexist") {
            return Ok((false, "already".to_string()));
        }

        Ok((false, message))
    }

    fn resolve_target_playlist(
        &self,
        playlists: &[FuviPlaylist],
        target_playlist_id: &str,
        new_playlist_name: &str,
        log: &dyn Fn(&str),
    ) -> Result<FuviPlaylist, String> {
        if !target_playlist_id.trim().is_empty() {
            if let Some(target) = Self::find_playlist(playlists, target_playlist_id) {
                return Ok(target.clone());
            }
            return Err(format!("Playlist Fuvi introuvable: {target_playlist_id}"));
        }

        if new_playlist_name.trim().is_empty() {
            return Err("Fournis target_playlist_id ou new_playlist_name".to_string());
        }

        let created = self.create_playlist(new_playlist_name)?;
        if !created {
            return Err("Impossible de creer la playlist Fuvi".to_string());
        }
        log(&format!("Playlist Fuvi creee: {new_playlist_name}"));

        let refreshed = self.get_playlists()?;
        refreshed
            .into_iter()
            .find(|playlist| playlist.title == new_playlist_name)
            .ok_or_else(|| "Playlist creee mais introuvable apres rafraichissement".to_string())
    }

    fn build_extended_plan(
        &self,
        playlist: &FuviPlaylist,
        track_pairs: &[(String, String)],
        log: &dyn Fn(&str),
    ) -> FuviExtendedPlan {
        let target_name = playlist.title.clone();
        let target_id = if playlist.id.trim().is_empty() {
            None
        } else {
            Some(playlist.id.clone())
        };

        let mut existing_ids: HashSet<i64> = HashSet::new();
        if let Some(downloads) = playlist.raw.get("downloads").and_then(Value::as_array) {
            for download in downloads {
                let id = download.get("id").map(value_to_i64).unwrap_or(0);
                if id > 0 {
                    existing_ids.insert(id);
                }
            }
        }

        let mut seen_ids = existing_ids;
        let mut entries: Vec<FuviExtendedEntry> = Vec::new();
        let mut addable = 0;
        let mut already_present = 0;
        let mut not_found = 0;
        let mut errors = 0;

        log(&format!("Pre-analyse Fuvi sur {} titres...", track_pairs.len()));

        for (index, (track_name, artist)) in track_pairs.iter().enumerate() {
            match self.find_extended_track(track_name, artist) {
                Ok(Some((track_id, fulltitle))) => {
                    if seen_ids.contains(&track_id) {
                        already_present += 1;
                        entries.push(FuviExtendedEntry {
                            index: index + 1,
                            artist: artist.clone(),
                            track_name: track_name.clone(),
                            status: "already_present".to_string(),
                            track_id: Some(track_id),
                            fulltitle: Some(fulltitle),
                            error: None,
                        });
                    } else {
                        seen_ids.insert(track_id);
                        addable += 1;
                        entries.push(FuviExtendedEntry {
                            index: index + 1,
                            artist: artist.clone(),
                            track_name: track_name.clone(),
                            status: "addable".to_string(),
                            track_id: Some(track_id),
                            fulltitle: Some(fulltitle),
                            error: None,
                        });
                    }
                }
                Ok(None) => {
                    not_found += 1;
                    entries.push(FuviExtendedEntry {
                        index: index + 1,
                        artist: artist.clone(),
                        track_name: track_name.clone(),
                        status: "not_found".to_string(),
                        track_id: None,
                        fulltitle: None,
                        error: None,
                    });
                }
                Err(err) => {
                    errors += 1;
                    entries.push(FuviExtendedEntry {
                        index: index + 1,
                        artist: artist.clone(),
                        track_name: track_name.clone(),
                        status: "error".to_string(),
                        track_id: None,
                        fulltitle: None,
                        error: Some(err),
                    });
                }
            }

            thread::sleep(Duration::from_millis(200));
        }

        FuviExtendedPlan {
            playlist: target_name,
            playlist_id: target_id,
            source_tracks: track_pairs.len(),
            addable,
            already_present,
            not_found,
            errors,
            entries,
        }
    }

    fn extended_plan_overview(plan: &FuviExtendedPlan, sample_size: usize) -> Value {
        let sample: Vec<Value> = plan
            .entries
            .iter()
            .take(sample_size)
            .map(|entry| {
                json!({
                    "index": entry.index,
                    "artist": entry.artist,
                    "track_name": entry.track_name,
                    "status": entry.status,
                    "track_id": entry.track_id,
                    "fulltitle": entry.fulltitle,
                    "error": entry.error,
                })
            })
            .collect();

        json!({
            "playlist": plan.playlist,
            "playlist_id": plan.playlist_id,
            "source_tracks": plan.source_tracks,
            "addable": plan.addable,
            "already_present": plan.already_present,
            "not_found": plan.not_found,
            "errors": plan.errors,
            "sample": sample,
        })
    }

    fn apply_extended_plan(
        &self,
        playlist: &FuviPlaylist,
        plan: &FuviExtendedPlan,
        log: &dyn Fn(&str),
    ) -> Result<Value, String> {
        if playlist.id.trim().is_empty() {
            return Err("playlist_id manquant pour appliquer le plan Fuvi".to_string());
        }

        let target_id = playlist.id.parse::<i64>().unwrap_or(0);
        if target_id <= 0 {
            return Err("playlist_id Fuvi invalide".to_string());
        }

        let target_name = if playlist.title.trim().is_empty() {
            format!("Playlist {target_id}")
        } else {
            playlist.title.clone()
        };

        let mut added = 0;
        let mut skipped = 0;
        let mut apply_errors = 0;

        for entry in &plan.entries {
            if entry.status != "addable" {
                continue;
            }

            let track_id = entry.track_id.unwrap_or(0);
            if track_id <= 0 {
                continue;
            }

            let fulltitle = entry
                .fulltitle
                .clone()
                .unwrap_or_else(|| track_id.to_string());

            match self.add_track_to_playlist(target_id, track_id) {
                Ok((true, _)) => {
                    added += 1;
                    log(&format!("Ajoutee: {fulltitle}"));
                }
                Ok((false, message)) if message == "already" => {
                    skipped += 1;
                    log(&format!("Deja presente: {fulltitle}"));
                }
                Ok((false, message)) => {
                    apply_errors += 1;
                    log(&format!("Erreur: {message} ({fulltitle})"));
                }
                Err(err) => {
                    apply_errors += 1;
                    log(&format!("Erreur: {err} ({fulltitle})"));
                }
            }

            thread::sleep(Duration::from_millis(200));
        }

        Ok(json!({
            "playlist": target_name,
            "playlist_id": playlist.id,
            "source_tracks": plan.source_tracks,
            "planned_addable": plan.addable,
            "added": added,
            "skipped": skipped,
            "not_found": plan.not_found,
            "planning_errors": plan.errors,
            "apply_errors": apply_errors,
        }))
    }
}

fn transfer_deezer_to_fuvi(
    paths: &AppPaths,
    deezer_playlist_id: &str,
    target_playlist_id: &str,
    new_playlist_name: &str,
    dry_run: bool,
    log: &dyn Fn(&str),
) -> Result<Value, String> {
    let mut deezer = DeezerService::open(paths)?;
    log("Session Deezer ouverte");

    let deezer_playlists = deezer.get_playlists()?;
    let source = DeezerService::find_playlist(&deezer_playlists, deezer_playlist_id)
        .ok_or_else(|| format!("Playlist Deezer introuvable: {deezer_playlist_id}"))?
        .clone();

    log(&format!("Lecture de la playlist Deezer: {}", source.title));

    let track_pairs = deezer.get_track_pairs(&source.id)?;
    if track_pairs.is_empty() {
        return Err("Aucun titre recupere depuis la playlist Deezer".to_string());
    }

    let fuvi = FuviService::open(paths)?;
    log("Session Fuvi ouverte");

    let fuvi_playlists = fuvi.get_playlists()?;
    let planning_target = if !target_playlist_id.trim().is_empty() {
        FuviService::find_playlist(&fuvi_playlists, target_playlist_id)
            .ok_or_else(|| format!("Playlist Fuvi introuvable: {target_playlist_id}"))?
            .clone()
    } else {
        if new_playlist_name.trim().is_empty() {
            return Err("Fournis target_playlist_id ou new_playlist_name".to_string());
        }

        FuviPlaylist {
            id: String::new(),
            title: new_playlist_name.to_string(),
            tracks: 0,
            raw: json!({"downloads": []}),
        }
    };

    let plan = fuvi.build_extended_plan(&planning_target, &track_pairs, log);
    let mut overview = FuviService::extended_plan_overview(&plan, 20);
    if let Some(map) = overview.as_object_mut() {
        map.insert(
            "source_playlist".to_string(),
            Value::String(source.title.clone()),
        );
    }

    if dry_run {
        if let Some(map) = overview.as_object_mut() {
            map.insert("preview_only".to_string(), Value::Bool(true));
        }
        return Ok(overview);
    }

    let apply_target = if !target_playlist_id.trim().is_empty() {
        planning_target
    } else {
        fuvi.resolve_target_playlist(&fuvi_playlists, "", new_playlist_name, log)?
    };

    let mut result = fuvi.apply_extended_plan(&apply_target, &plan, log)?;
    if let Some(map) = result.as_object_mut() {
        map.insert(
            "source_playlist".to_string(),
            Value::String(source.title.clone()),
        );
        map.insert("preview".to_string(), overview);
        map.insert("preview_only".to_string(), Value::Bool(false));
    }

    Ok(result)
}

fn build_download_preview(playlist: &FuviPlaylist, paths: &AppPaths) -> Value {
    let name = if playlist.title.trim().is_empty() {
        "playlist".to_string()
    } else {
        playlist.title.clone()
    };
    let folder = paths.downloads_dir.join(sanitize_path_segment(&name));

    let local_files = if folder.is_dir() {
        fs::read_dir(&folder)
            .ok()
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter_map(|entry| entry.file_type().ok())
                    .filter(|file_type| file_type.is_file())
                    .count()
            })
            .unwrap_or(0)
    } else {
        0
    };

    let total_tracks = playlist
        .raw
        .get("downloads")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let pending_estimate = total_tracks.saturating_sub(local_files);

    json!({
        "playlist": name,
        "folder": to_rel_path(&folder, &paths.base_dir),
        "total_tracks": total_tracks,
        "local_files": local_files,
        "pending_estimate": pending_estimate,
    })
}

fn download_playlist_tracks(
    fuvi: &FuviService,
    playlist: &FuviPlaylist,
    paths: &AppPaths,
    log: &dyn Fn(&str),
) -> Result<Value, String> {
    let name = if playlist.title.trim().is_empty() {
        "playlist".to_string()
    } else {
        playlist.title.clone()
    };
    let downloads = playlist
        .raw
        .get("downloads")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let folder = paths.downloads_dir.join(sanitize_path_segment(&name));
    fs::create_dir_all(&folder)
        .map_err(|err| format!("Impossible de creer le dossier de telechargement: {err}"))?;

    let mut downloaded = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;

    log(&format!(
        "Telechargement dans: {}",
        to_rel_path(&folder, &paths.base_dir)
    ));

    let total = downloads.len();
    for (index, track) in downloads.into_iter().enumerate() {
        let track_id = track.get("id").map(value_to_i64).unwrap_or(0);
        if track_id <= 0 {
            failed += 1;
            log(&format!("[{}/{}] erreur: id track invalide", index + 1, total));
            continue;
        }

        match fuvi.get_download_url(track_id, "mp3") {
            Ok(info) => {
                let url = info.get("url").map(value_to_string).unwrap_or_default();
                let raw_filename = info
                    .get("filename")
                    .map(value_to_string)
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or_else(|| format!("{track_id}.mp3"));
                let filename = sanitize_filename(&raw_filename);
                let filepath = folder.join(filename.clone());

                if filepath.exists() {
                    skipped += 1;
                    log(&format!("[{}/{}] deja present: {}", index + 1, total, filename));
                    continue;
                }

                if url.trim().is_empty() {
                    failed += 1;
                    log(&format!(
                        "[{}/{}] erreur: URL de telechargement manquante",
                        index + 1,
                        total
                    ));
                    continue;
                }

                match download_to_file(&fuvi.client, &url, &filepath) {
                    Ok(()) => {
                        downloaded += 1;
                        log(&format!("[{}/{}] telecharge: {}", index + 1, total, filename));
                    }
                    Err(err) => {
                        failed += 1;
                        log(&format!("[{}/{}] erreur: {}", index + 1, total, err));
                    }
                }
            }
            Err(err) => {
                failed += 1;
                log(&format!("[{}/{}] erreur: {}", index + 1, total, err));
            }
        }

        thread::sleep(Duration::from_millis(200));
    }

    Ok(json!({
        "playlist": name,
        "folder": to_rel_path(&folder, &paths.base_dir),
        "total": total,
        "downloaded": downloaded,
        "skipped": skipped,
        "failed": failed,
    }))
}

fn run_job_action(
    action: &str,
    payload: &Value,
    paths: &AppPaths,
    log: &dyn Fn(&str),
) -> Result<Value, String> {
    match action {
        "deezer_split" => job_deezer_split(payload, paths, log),
        "deezer_delete" => job_deezer_delete(payload, paths, log),
        "fuvi_build" => job_fuvi_build(payload, paths, log),
        "fuvi_download" => job_fuvi_download(payload, paths, log),
        _ => Err(format!("Action de job inconnue: {action}")),
    }
}

fn job_deezer_split(payload: &Value, paths: &AppPaths, log: &dyn Fn(&str)) -> Result<Value, String> {
    let playlist_id = payload_str(payload, "playlist_id");
    let mode = payload_str(payload, "mode").to_lowercase();
    let by_decade = mode == "decade";
    let dry_run = payload_bool(payload, "dry_run", true);

    if playlist_id.is_empty() {
        return Err("playlist_id requis".to_string());
    }

    let mut deezer = DeezerService::open(paths)?;
    log("Session Deezer ouverte");

    let playlists = deezer.get_playlists()?;
    let source = DeezerService::find_playlist(&playlists, &playlist_id)
        .ok_or_else(|| format!("Playlist Deezer introuvable: {playlist_id}"))?
        .clone();

    let source_title = source.title.clone();
    let prefix = {
        let value = payload_str(payload, "prefix");
        if value.trim().is_empty() {
            source_title.clone()
        } else {
            value
        }
    };

    log(&format!("Analyse des titres pour: {source_title}"));

    let mut plan = deezer.build_split_plan(&source.id, &source_title, &prefix, by_decade)?;
    let mut overview = DeezerService::split_plan_overview(&plan);

    log(&format!(
        "Pre-etat split: {} playlists cibles, {} a creer, {} titres sans annee.",
        plan.groups, plan.new_playlists_needed, plan.unknown_count
    ));

    for target in &plan.targets {
        let state = if target.exists { "existante" } else { "a creer" };
        log(&format!(
            "Plan: [{}] {} -> {} titres ({})",
            target.key, target.title, target.tracks, state
        ));
    }

    if dry_run {
        if let Some(map) = overview.as_object_mut() {
            map.insert("preview_only".to_string(), Value::Bool(true));
        }
        return Ok(overview);
    }

    let mut result = deezer.apply_split_plan(&mut plan, log);
    if let Some(map) = result.as_object_mut() {
        map.insert("preview".to_string(), overview);
        map.insert("preview_only".to_string(), Value::Bool(false));
    }

    Ok(result)
}

fn job_deezer_delete(payload: &Value, paths: &AppPaths, log: &dyn Fn(&str)) -> Result<Value, String> {
    let dry_run = payload_bool(payload, "dry_run", true);
    let raw_ids = payload
        .get("playlist_ids")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let playlist_ids: Vec<String> = raw_ids
        .into_iter()
        .map(|item| value_to_string(&item).trim().to_string())
        .filter(|value| !value.is_empty())
        .collect();

    if playlist_ids.is_empty() {
        return Err("Selectionne au moins une playlist Deezer.".to_string());
    }

    let mut deezer = DeezerService::open(paths)?;
    let playlists = deezer.get_playlists()?;
    let plan = DeezerService::build_delete_plan(&playlists, &playlist_ids);

    log(&format!(
        "Pre-etat suppression Deezer: {} trouvees, {} introuvables.",
        plan.targets.len(),
        plan.missing_ids.len()
    ));

    for target in &plan.targets {
        log(&format!("Suppression prevue: {} ({})", target.title, target.id));
    }
    for missing in &plan.missing_ids {
        log(&format!("ID introuvable: {missing}"));
    }

    if dry_run {
        return Ok(json!({
            "total_playlists": plan.total_playlists,
            "selected_count": plan.selected_count,
            "targets": plan.targets,
            "missing_ids": plan.missing_ids,
            "preview_only": true,
        }));
    }

    let mut result = deezer.apply_delete_plan(&plan, log);
    if let Some(map) = result.as_object_mut() {
        map.insert(
            "preview".to_string(),
            json!({
                "total_playlists": plan.total_playlists,
                "selected_count": plan.selected_count,
                "targets": plan.targets,
                "missing_ids": plan.missing_ids,
                "preview_only": true,
            }),
        );
        map.insert("preview_only".to_string(), Value::Bool(false));
    }

    Ok(result)
}

fn job_fuvi_build(payload: &Value, paths: &AppPaths, log: &dyn Fn(&str)) -> Result<Value, String> {
    let deezer_playlist_id = payload_str(payload, "deezer_playlist_id");
    let target_playlist_id = payload_str(payload, "target_playlist_id");
    let new_playlist_name = payload_str(payload, "new_playlist_name");
    let auto_download = payload_bool(payload, "auto_download", false);
    let dry_run = payload_bool(payload, "dry_run", true);

    if deezer_playlist_id.is_empty() {
        return Err("deezer_playlist_id requis".to_string());
    }

    let mut result = transfer_deezer_to_fuvi(
        paths,
        &deezer_playlist_id,
        &target_playlist_id,
        &new_playlist_name,
        dry_run,
        log,
    )?;

    if let Some(map) = result.as_object() {
        if let Some(addable) = map.get("addable") {
            let source_tracks = map.get("source_tracks").map(value_to_i64).unwrap_or(0);
            let already_present = map
                .get("already_present")
                .map(value_to_i64)
                .unwrap_or(0);
            let not_found = map.get("not_found").map(value_to_i64).unwrap_or(0);
            log(&format!(
                "Pre-etat Fuvi: {} titres source, {} ajoutables, {} deja presents, {} introuvables.",
                source_tracks,
                value_to_i64(addable),
                already_present,
                not_found
            ));
        } else if let Some(planned_addable) = map.get("planned_addable") {
            let added = map.get("added").map(value_to_i64).unwrap_or(0);
            let skipped = map.get("skipped").map(value_to_i64).unwrap_or(0);
            log(&format!(
                "Plan Fuvi applique: {} prevus, {} ajoutes, {} ignores.",
                value_to_i64(planned_addable),
                added,
                skipped
            ));
        }
    }

    if auto_download && !dry_run {
        let fuvi = FuviService::open(paths)?;
        let playlists = fuvi.get_playlists()?;
        let target_playlist_id = result
            .get("playlist_id")
            .map(value_to_string)
            .unwrap_or_default();
        let target = FuviService::find_playlist(&playlists, &target_playlist_id)
            .ok_or_else(|| "Playlist Fuvi introuvable apres ajout".to_string())?
            .clone();

        let preview = build_download_preview(&target, paths);
        let download = download_playlist_tracks(&fuvi, &target, paths, log)?;
        if let Some(map) = result.as_object_mut() {
            map.insert("download_preview".to_string(), preview);
            map.insert("download".to_string(), download);
        }
    } else if auto_download && dry_run {
        if let Some(map) = result.as_object_mut() {
            map.insert("download_preview_requested".to_string(), Value::Bool(true));
        }
    }

    Ok(result)
}

fn job_fuvi_download(payload: &Value, paths: &AppPaths, log: &dyn Fn(&str)) -> Result<Value, String> {
    let playlist_id = payload_str(payload, "playlist_id");
    let dry_run = payload_bool(payload, "dry_run", true);

    if playlist_id.is_empty() {
        return Err("playlist_id requis".to_string());
    }

    let fuvi = FuviService::open(paths)?;
    let playlists = fuvi.get_playlists()?;
    let target = FuviService::find_playlist(&playlists, &playlist_id)
        .ok_or_else(|| format!("Playlist Fuvi introuvable: {playlist_id}"))?
        .clone();

    let mut preview = build_download_preview(&target, paths);
    log(&format!(
        "Pre-etat telechargement: {} tracks, {} fichiers locaux, {} restants (estimation).",
        preview.get("total_tracks").map(value_to_i64).unwrap_or(0),
        preview.get("local_files").map(value_to_i64).unwrap_or(0),
        preview
            .get("pending_estimate")
            .map(value_to_i64)
            .unwrap_or(0)
    ));

    if dry_run {
        if let Some(map) = preview.as_object_mut() {
            map.insert("preview_only".to_string(), Value::Bool(true));
        }
        return Ok(preview);
    }

    download_playlist_tracks(&fuvi, &target, paths, log)
}

fn cookie_status(provider: Provider, paths: &AppPaths) -> CookieStatus {
    let path = provider.file_path(paths);
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "cookies.json".to_string());

    let mut status = CookieStatus {
        provider: provider.as_str().to_string(),
        file_name,
        exists: path.is_file(),
        valid_json: false,
        cookie_count: 0,
        size_bytes: 0,
        updated_at: None,
        error: None,
        auth_valid: None,
        auth_error: None,
        ready: false,
    };

    if !status.exists {
        return status;
    }

    if let Ok(metadata) = fs::metadata(path) {
        status.size_bytes = metadata.len();
        status.updated_at = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs_f64());
    }

    let parsed = read_cookie_entries(path, provider.default_domain());
    let cookies = match parsed {
        Ok(value) => value,
        Err(err) => {
            status.error = Some(err);
            return status;
        }
    };

    status.valid_json = true;
    status.cookie_count = cookies.len();

    let auth_result = match provider {
        Provider::Deezer => {
            let mut deezer = match DeezerService::open(paths) {
                Ok(value) => value,
                Err(err) => {
                    status.auth_valid = Some(false);
                    status.auth_error = Some(err);
                    status.ready = false;
                    return status;
                }
            };
            deezer.ensure_session_valid().map(|_| ())
        }
        Provider::Fuvi => {
            let fuvi = match FuviService::open(paths) {
                Ok(value) => value,
                Err(err) => {
                    status.auth_valid = Some(false);
                    status.auth_error = Some(err);
                    status.ready = false;
                    return status;
                }
            };
            fuvi.ensure_session_valid().map(|_| ())
        }
    };

    match auth_result {
        Ok(()) => {
            status.auth_valid = Some(true);
        }
        Err(err) => {
            status.auth_valid = Some(false);
            status.auth_error = Some(err);
        }
    }

    status.ready = status.valid_json && status.auth_valid == Some(true);
    status
}

fn all_cookies_status(paths: &AppPaths) -> HashMap<String, CookieStatus> {
    let deezer = cookie_status(Provider::Deezer, paths);
    let fuvi = cookie_status(Provider::Fuvi, paths);

    HashMap::from([
        ("deezer".to_string(), deezer),
        ("fuvi".to_string(), fuvi),
    ])
}

fn paths_snapshot(state: &State<AppState>) -> Result<AppPaths, String> {
    state
        .paths
        .lock()
        .map_err(|_| "Etat interne indisponible.".to_string())
        .map(|paths| paths.clone())
}

fn downloads_directory_response(paths: &AppPaths) -> DownloadsDirectoryResponse {
    DownloadsDirectoryResponse {
        path: paths.downloads_dir.to_string_lossy().to_string(),
        is_default: paths.downloads_dir == paths.default_downloads_dir,
    }
}

#[tauri::command]
fn get_cookies_status(state: State<AppState>) -> Result<CookiesStatusResponse, String> {
    let paths = paths_snapshot(&state)?;
    Ok(CookiesStatusResponse {
        cookies: all_cookies_status(&paths),
    })
}

#[tauri::command]
fn upload_cookies_json(
    provider: String,
    content: String,
    state: State<AppState>,
) -> Result<CookieUploadResponse, String> {
    let paths = paths_snapshot(&state)?;
    let provider_enum = Provider::from_str(&provider)?;
    let path = provider_enum.file_path(&paths);

    let payload: Value = serde_json::from_str(&content)
        .map_err(|err| format!("JSON invalide: ligne {}, colonne {}.", err.line(), err.column()))?;
    let normalized = normalize_cookies_payload(payload, provider_enum.default_domain())?;

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Impossible de creer le dossier des cookies: {err}"))?;
    }

    let mut file = fs::File::create(path)
        .map_err(|err| format!("Impossible d'ecrire le fichier cookies: {err}"))?;
    let serialized = serde_json::to_string_pretty(&Value::Array(normalized))
        .map_err(|err| format!("Erreur de serialisation JSON: {err}"))?;
    file.write_all(serialized.as_bytes())
        .map_err(|err| format!("Impossible d'ecrire les cookies: {err}"))?;
    file.write_all(b"\n")
        .map_err(|err| format!("Impossible de finaliser le fichier cookies: {err}"))?;

    let status = cookie_status(provider_enum, &paths);
    Ok(CookieUploadResponse {
        ok: true,
        cookie: status,
    })
}

#[tauri::command]
fn get_deezer_playlists(state: State<AppState>) -> Result<PlaylistsResponse, String> {
    let paths = paths_snapshot(&state)?;
    let mut deezer = DeezerService::open(&paths)?;
    let playlists = deezer.get_playlists()?;
    Ok(PlaylistsResponse {
        playlists: playlists
            .into_iter()
            .map(|playlist| PlaylistSummary {
                id: playlist.id,
                title: playlist.title,
                tracks: playlist.tracks,
            })
            .collect(),
    })
}

#[tauri::command]
fn get_fuvi_playlists(state: State<AppState>) -> Result<PlaylistsResponse, String> {
    let paths = paths_snapshot(&state)?;
    let fuvi = FuviService::open(&paths)?;
    let playlists = fuvi.get_playlists()?;
    Ok(PlaylistsResponse {
        playlists: playlists
            .into_iter()
            .map(|playlist| PlaylistSummary {
                id: playlist.id,
                title: playlist.title,
                tracks: playlist.tracks,
            })
            .collect(),
    })
}

#[tauri::command]
fn get_downloads_directory(state: State<AppState>) -> Result<DownloadsDirectoryResponse, String> {
    let paths = paths_snapshot(&state)?;
    Ok(downloads_directory_response(&paths))
}

#[tauri::command]
fn set_downloads_directory(
    path: String,
    state: State<AppState>,
) -> Result<DownloadsDirectoryResponse, String> {
    let mut paths = state
        .paths
        .lock()
        .map_err(|_| "Etat interne indisponible.".to_string())?;

    let next_dir = if path.trim().is_empty() {
        paths.default_downloads_dir.clone()
    } else {
        PathBuf::from(path.trim())
    };

    fs::create_dir_all(&next_dir)
        .map_err(|err| format!("Impossible de creer le dossier de telechargement: {err}"))?;

    save_downloads_dir_setting(&paths.settings_file, &next_dir)?;
    paths.downloads_dir = next_dir;

    Ok(downloads_directory_response(&paths))
}

#[tauri::command]
fn pick_downloads_directory() -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    {
        let script = r#"POSIX path of (choose folder with prompt "Choisir le dossier de telechargement")"#;
        let output = Command::new("osascript")
            .arg("-e")
            .arg(script)
            .output()
            .map_err(|err| format!("Impossible d'ouvrir le selecteur de dossier: {err}"))?;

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
fn list_jobs(state: State<AppState>) -> Result<JobsResponse, String> {
    Ok(JobsResponse {
        jobs: state.jobs.list_summary(),
    })
}

#[tauri::command]
fn get_job(job_id: String, state: State<AppState>) -> Result<Job, String> {
    state
        .jobs
        .get(&job_id)
        .ok_or_else(|| "Job introuvable".to_string())
}

#[tauri::command]
fn start_job(action: String, payload: Value, state: State<AppState>) -> Result<StartJobResponse, String> {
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

fn initialize_paths(app: &tauri::AppHandle) -> Result<AppPaths, String> {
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
        .map_err(|err| format!("Impossible de creer le dossier app_data: {err}"))?;

    let default_downloads_dir = base_dir.join("downloads");
    let settings_file = base_dir.join("settings.json");
    let downloads_dir = load_downloads_dir_setting(&settings_file)
        .unwrap_or_else(|| default_downloads_dir.clone());
    let deezer_cookies_file = base_dir.join("www.deezer.com_cookies.json");
    let fuvi_cookies_file = base_dir.join("music.fuvi-clan.com_cookies.json");

    fs::create_dir_all(&downloads_dir)
        .map_err(|err| format!("Impossible de creer le dossier downloads: {err}"))?;

    Ok(AppPaths {
        base_dir,
        downloads_dir,
        default_downloads_dir,
        settings_file,
        deezer_cookies_file,
        fuvi_cookies_file,
    })
}

fn load_downloads_dir_setting(settings_file: &Path) -> Option<PathBuf> {
    let raw = fs::read_to_string(settings_file).ok()?;
    let payload = serde_json::from_str::<Value>(&raw).ok()?;
    let path = payload.get("downloads_dir").map(value_to_string)?;
    if path.trim().is_empty() {
        return None;
    }
    Some(PathBuf::from(path))
}

fn save_downloads_dir_setting(settings_file: &Path, downloads_dir: &Path) -> Result<(), String> {
    if let Some(parent) = settings_file.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Impossible de creer le dossier de configuration: {err}"))?;
    }

    let payload = json!({
        "downloads_dir": downloads_dir.to_string_lossy(),
        "updated_at": now_epoch_seconds(),
    });

    let serialized = serde_json::to_string_pretty(&payload)
        .map_err(|err| format!("Erreur de serialisation de la configuration: {err}"))?;
    fs::write(settings_file, format!("{serialized}\n"))
        .map_err(|err| format!("Impossible d'ecrire la configuration: {err}"))?;
    Ok(())
}

fn header_value(value: &str) -> Result<HeaderValue, String> {
    HeaderValue::from_str(value).map_err(|err| format!("Header invalide: {err}"))
}

fn client_with_cookies(
    cookie_file: &Path,
    default_domain: &str,
    headers: HeaderMap,
) -> Result<Client, String> {
    let (client, _) = client_and_jar_with_cookies(cookie_file, default_domain, headers)?;
    Ok(client)
}

fn client_and_jar_with_cookies(
    cookie_file: &Path,
    default_domain: &str,
    headers: HeaderMap,
) -> Result<(Client, Arc<Jar>), String> {
    let cookies = read_cookie_entries(cookie_file, default_domain)?;
    let jar = Arc::new(Jar::default());

    for cookie in cookies {
        let cookie_domain = if cookie.domain.trim().is_empty() {
            default_domain.to_string()
        } else {
            cookie.domain.clone()
        };
        let host = cookie_domain.trim_start_matches('.');
        let cookie_url = Url::parse(&format!("https://{host}/"))
            .unwrap_or_else(|_| Url::parse("https://example.com/").expect("static URL"));
        let cookie_str = format!("{}={}; Domain={}; Path=/", cookie.name, cookie.value, cookie_domain);
        jar.add_cookie_str(&cookie_str, &cookie_url);
    }

    let client = Client::builder()
        .default_headers(headers)
        .cookie_provider(Arc::clone(&jar))
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECONDS))
        .build()
        .map_err(|err| format!("Impossible d'initialiser le client HTTP: {err}"))?;

    Ok((client, jar))
}

fn read_cookie_entries(path: &Path, default_domain: &str) -> Result<Vec<CookieEntry>, String> {
    let raw = fs::read_to_string(path).map_err(|err| {
        if err.kind() == io::ErrorKind::NotFound {
            format!("Fichier {} introuvable.", path.display())
        } else {
            format!("Impossible de lire {}: {err}", path.display())
        }
    })?;

    let payload: Value = serde_json::from_str(&raw)
        .map_err(|err| format!("JSON invalide dans {}: {err}", path.display()))?;
    let normalized = normalize_cookies_payload(payload, default_domain)?;

    let mut out = Vec::new();
    for item in normalized {
        if let Some(map) = item.as_object() {
            let name = map
                .get("name")
                .map(value_to_string)
                .unwrap_or_default();
            let value = map
                .get("value")
                .map(value_to_string)
                .unwrap_or_default();
            let domain = map
                .get("domain")
                .map(value_to_string)
                .filter(|domain| !domain.trim().is_empty())
                .unwrap_or_else(|| default_domain.to_string());

            if !name.is_empty() {
                out.push(CookieEntry {
                    name,
                    value,
                    domain,
                });
            }
        }
    }

    Ok(out)
}

fn normalize_cookies_payload(payload: Value, default_domain: &str) -> Result<Vec<Value>, String> {
    let normalized_payload = if payload.is_object() {
        payload
            .get("cookies")
            .cloned()
            .ok_or_else(|| "Format JSON invalide: tableau attendu ou objet {\"cookies\":[...]}.".to_string())?
    } else {
        payload
    };

    let array = normalized_payload.as_array().cloned().ok_or_else(|| {
        "Format JSON invalide: tableau attendu ou objet {\"cookies\":[...]}.".to_string()
    })?;

    if array.is_empty() {
        return Err("Le fichier JSON ne contient aucun cookie.".to_string());
    }

    let mut normalized: Vec<Value> = Vec::new();
    for (index, item) in array.into_iter().enumerate() {
        let mut object: Map<String, Value> = item
            .as_object()
            .cloned()
            .ok_or_else(|| format!("Cookie #{}: objet attendu.", index + 1))?;

        let name = object
            .get("name")
            .map(value_to_string)
            .unwrap_or_default()
            .trim()
            .to_string();
        if name.is_empty() {
            return Err(format!("Cookie #{}: champ 'name' manquant.", index + 1));
        }

        if !object.contains_key("value") || object.get("value").is_some_and(Value::is_null) {
            return Err(format!("Cookie #{}: champ 'value' manquant.", index + 1));
        }

        let value = object
            .get("value")
            .map(value_to_string)
            .unwrap_or_default();
        let domain = object
            .get("domain")
            .map(value_to_string)
            .filter(|raw| !raw.trim().is_empty())
            .unwrap_or_else(|| default_domain.to_string());

        object.insert("name".to_string(), Value::String(name));
        object.insert("value".to_string(), Value::String(value));
        object.insert("domain".to_string(), Value::String(domain));

        normalized.push(Value::Object(object));
    }

    Ok(normalized)
}

fn payload_str(payload: &Value, key: &str) -> String {
    payload
        .get(key)
        .map(value_to_string)
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn payload_bool(payload: &Value, key: &str, default: bool) -> bool {
    match payload.get(key) {
        None => default,
        Some(Value::Bool(value)) => *value,
        Some(Value::String(value)) => {
            let normalized = value.trim().to_lowercase();
            matches!(normalized.as_str(), "1" | "true" | "yes" | "on" | "oui")
        }
        Some(Value::Number(number)) => number.as_i64().unwrap_or(0) != 0,
        Some(_) => default,
    }
}

fn value_to_i64(value: &Value) -> i64 {
    match value {
        Value::Number(number) => number.as_i64().unwrap_or(0),
        Value::String(raw) => raw.parse::<i64>().unwrap_or(0),
        Value::Bool(true) => 1,
        _ => 0,
    }
}

fn value_to_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(boolean) => boolean.to_string(),
        Value::Null => String::new(),
        _ => compact_json(value),
    }
}

fn compact_json(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "<json>".to_string())
}

fn json_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(boolean) => *boolean,
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                return integer != 0;
            }
            if let Some(unsigned) = number.as_u64() {
                return unsigned != 0;
            }
            number.as_f64().is_some_and(|float| float != 0.0)
        }
        Value::String(text) => !text.is_empty(),
        Value::Array(values) => !values.is_empty(),
        Value::Object(entries) => !entries.is_empty(),
    }
}

fn extract_year(date_str: &str) -> String {
    if date_str.len() >= 4 {
        let year = &date_str[0..4];
        if year.chars().all(|char| char.is_ascii_digit()) {
            let number = year.parse::<i32>().unwrap_or(0);
            if number >= 1900 {
                return year.to_string();
            }
        }
    }
    "Inconnue".to_string()
}

fn to_rel_path(path: &Path, base: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn sanitize_path_segment(input: &str) -> String {
    let mut output = String::new();
    for ch in input.chars() {
        if ch.is_ascii_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            output.push('-');
        } else {
            output.push(ch);
        }
    }

    let cleaned = output.trim().trim_matches('.').to_string();
    if cleaned.is_empty() {
        "playlist".to_string()
    } else {
        cleaned
    }
}

fn sanitize_filename(input: &str) -> String {
    let name = sanitize_path_segment(input);
    if name.is_empty() {
        "track.mp3".to_string()
    } else {
        name
    }
}

fn download_to_file(client: &Client, url: &str, file_path: &Path) -> Result<(), String> {
    let response = client
        .get(url)
        .send()
        .map_err(|err| map_reqwest_error(&err))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }

    let mut reader = response;
    let mut out = fs::File::create(file_path)
        .map_err(|err| format!("Impossible de creer {}: {err}", file_path.display()))?;
    let mut buffer = [0_u8; 8192];

    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|err| format!("Erreur de lecture HTTP: {err}"))?;
        if read == 0 {
            break;
        }
        out.write_all(&buffer[..read])
            .map_err(|err| format!("Erreur d'ecriture fichier: {err}"))?;
    }

    Ok(())
}

fn map_reqwest_error(err: &reqwest::Error) -> String {
    if err.is_timeout() {
        return "Timeout reseau vers un service externe. Reessaie dans quelques secondes.".to_string();
    }
    if err.is_connect() {
        return "Connexion interrompue vers un service externe. Reessaie dans quelques secondes."
            .to_string();
    }

    let message = err.to_string();
    let lower = message.to_lowercase();
    if lower.contains("connection aborted") || lower.contains("remotedisconnected") {
        return "Connexion distante interrompue. Reessaie dans quelques secondes.".to_string();
    }

    if lower.contains("dns") || lower.contains("name or service not known") {
        return "Resolution DNS impossible vers le service externe.".to_string();
    }

    message
}

fn api_error_message(message: &str) -> String {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return "Erreur inconnue".to_string();
    }

    let lower = trimmed.to_lowercase();
    if lower.contains("timeout") {
        return "Timeout reseau vers un service externe. Reessaie dans quelques secondes.".to_string();
    }
    if lower.contains("connection") && lower.contains("interromp") {
        return "Connexion interrompue vers un service externe. Reessaie dans quelques secondes."
            .to_string();
    }

    trimmed.to_string()
}

fn now_epoch_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or(0.0)
}

fn format_time_hms() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);

    let day_seconds = now % 86_400;
    let hours = day_seconds / 3_600;
    let minutes = (day_seconds % 3_600) / 60;
    let seconds = day_seconds % 60;
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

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
            get_deezer_playlists,
            get_fuvi_playlists,
            get_downloads_directory,
            set_downloads_directory,
            pick_downloads_directory,
            list_jobs,
            get_job,
            start_job,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
