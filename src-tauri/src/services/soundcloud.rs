use std::collections::HashSet;
use std::time::Duration;

use regex::Regex;
use reqwest::blocking::Client;
use reqwest::header::{
    HeaderMap, ACCEPT, ACCEPT_ENCODING, AUTHORIZATION, CONTENT_TYPE, ORIGIN, REFERER, USER_AGENT,
};
use reqwest::redirect::Policy;
use serde_json::Value;

use crate::config::AppPaths;
use crate::cookies::{load_jar, read_cookie_entries, Provider, REQUEST_TIMEOUT_SECONDS};
use crate::models::PlaylistSummary;
use crate::utils::{header_value, map_reqwest_error};

const SOUNDCLOUD_WEB_BASE: &str = "https://soundcloud.com";
const SOUNDCLOUD_API_BASE: &str = "https://api-v2.soundcloud.com";
const MAX_PLAYLIST_PAGES: usize = 8;
const MAX_LIKES_COUNT_PAGES: usize = 16;
const MAX_LIKED_TRACK_PAGES: usize = 24;
const LIKES_PLAYLIST_ID: &str = "soundcloud:likes";
const LIKES_PLAYLIST_TITLE: &str = "Mes Likes";

#[derive(Clone)]
pub struct SoundcloudDownloadTrack {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub isrc: Option<String>,
    pub year: Option<i32>,
    pub track_number: Option<u32>,
    pub total_tracks: Option<u32>,
    pub disc_number: Option<u32>,
    pub artwork_url: Option<String>,
    pub permalink_url: Option<String>,
    pub download_url: Option<String>,
    pub extension: String,
    pub error: Option<String>,
}

pub struct SoundcloudService {
    client: Client,
    oauth_token: String,
    client_id: String,
}

impl SoundcloudService {
    pub fn open(paths: &AppPaths) -> Result<Self, String> {
        let cookies = read_cookie_entries(
            &paths.soundcloud_cookies_file,
            Provider::Soundcloud.default_domain(),
        )?;

        let oauth_token = cookies
            .iter()
            .find_map(|cookie| {
                let name = cookie.name.trim();
                if name == "oauth_token" || name == "oauth_token_readonly" {
                    let value = cookie.value.trim().trim_matches('"').trim();
                    if !value.is_empty() {
                        return Some(value.to_string());
                    }
                }
                None
            })
            .ok_or_else(|| {
                "Le fichier cookies SoundCloud doit contenir le cookie 'oauth_token'.".to_string()
            })?;

        let mut headers = HeaderMap::new();
        headers.insert(
            USER_AGENT,
            header_value("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/137.0.0.0 Safari/537.36")?,
        );
        headers.insert(ACCEPT, header_value("application/json, text/plain, */*")?);
        headers.insert(ACCEPT_ENCODING, header_value("identity")?);
        headers.insert(CONTENT_TYPE, header_value("application/json")?);
        headers.insert(REFERER, header_value("https://soundcloud.com/discover")?);
        headers.insert(ORIGIN, header_value("https://soundcloud.com")?);

        let jar = load_jar(
            &paths.soundcloud_cookies_file,
            Provider::Soundcloud.default_domain(),
        )?;

        let client = Client::builder()
            .default_headers(headers)
            .cookie_provider(jar)
            .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECONDS))
            .redirect(Policy::none())
            .build()
            .map_err(|e| format!("Impossible de construire le client HTTP SoundCloud: {e}"))?;

        let client_id = Self::fetch_client_id_with_client(&client)?;

        Ok(Self {
            client,
            oauth_token,
            client_id,
        })
    }

    fn fetch_client_id_with_client(client: &Client) -> Result<String, String> {
        let response = client
            .get(format!("{SOUNDCLOUD_WEB_BASE}/discover"))
            .header(ACCEPT, "text/html,application/xhtml+xml")
            .send()
            .map_err(|e| map_reqwest_error(&e))?;

        let status = response.status();
        if !status.is_success() {
            return Err(format!(
                "Impossible de charger SoundCloud /discover (HTTP {}).",
                status.as_u16()
            ));
        }

        let body = response
            .text()
            .map_err(|e| format!("Erreur de lecture reponse SoundCloud /discover: {e}"))?;

        Self::extract_client_id(&body).ok_or_else(|| {
            "Impossible d'extraire client_id depuis SoundCloud /discover.".to_string()
        })
    }

    fn extract_client_id(html: &str) -> Option<String> {
        for marker in [
            "\"hydratable\":\"apiClient\"",
            "\\\"hydratable\\\":\\\"apiClient\\\"",
        ] {
            if let Some(pos) = html.find(marker) {
                let tail = &html[pos..];
                if let Some(id) = extract_id_after_key(tail, "\"id\":\"") {
                    return Some(id);
                }
                if let Some(id) = extract_id_after_key(tail, "\\\"id\\\":\\\"") {
                    return Some(id);
                }
            }
        }

        let legacy_re = Regex::new(r#"client_id[\"':= ]+[\"']([A-Za-z0-9]{16,64})[\"']"#).ok()?;
        legacy_re
            .captures(html)
            .and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()))
    }

    fn parse_json_response(
        &self,
        context: &str,
        status: reqwest::StatusCode,
        body: &str,
    ) -> Result<Value, String> {
        if body.trim().is_empty() {
            return Ok(Value::Null);
        }

        if let Some(value) = parse_json_with_fallback(body) {
            return Ok(value);
        }

        let lower = body.to_lowercase();
        if lower.contains("<html") || lower.contains("<!doctype") {
            return Err(format!(
                "SoundCloud a renvoye une page HTML sur {context} (HTTP {}).",
                status.as_u16()
            ));
        }

        let snippet = body
            .replace('\n', " ")
            .replace('\r', " ")
            .chars()
            .take(220)
            .collect::<String>();

        Err(format!(
            "Reponse SoundCloud invalide sur {context} (HTTP {}): {snippet}",
            status.as_u16()
        ))
    }

    fn parse_api_error(
        &self,
        context: &str,
        status: reqwest::StatusCode,
        payload: &Value,
    ) -> String {
        if status.as_u16() == 401 {
            return "Session SoundCloud invalide (HTTP 401). Verifie le cookie oauth_token exporte depuis soundcloud.com."
                .to_string();
        }

        if status.as_u16() == 403 {
            return format!(
                "SoundCloud bloque l'acces a {context} (HTTP 403). Reessaie depuis un reseau non filtre puis reimporte les cookies."
            );
        }

        let mut details: Vec<String> = Vec::new();

        if let Some(message) = payload
            .pointer("/errors/0/title")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            details.push(message.to_string());
        }

        if let Some(message) = payload
            .pointer("/errors/0/detail")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            details.push(message.to_string());
        }

        if let Some(message) = payload
            .get("error")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            details.push(message.to_string());
        }

        if let Some(message) = payload
            .get("message")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            details.push(message.to_string());
        }

        let message = if details.is_empty() {
            "Erreur inconnue SoundCloud".to_string()
        } else {
            details.join(" | ")
        };

        format!(
            "Erreur SoundCloud {context} (HTTP {}): {message}",
            status.as_u16()
        )
    }

    fn with_client_id(&self, url: &str) -> String {
        if url.contains("client_id=") {
            return url.to_string();
        }

        if url.contains('?') {
            format!("{url}&client_id={}", self.client_id)
        } else {
            format!("{url}?client_id={}", self.client_id)
        }
    }

    fn api_get_json(&self, context: &str, url: &str) -> Result<Value, String> {
        let response = self
            .client
            .get(url)
            .header(ACCEPT, "application/json")
            .header(AUTHORIZATION, format!("OAuth {}", self.oauth_token))
            .send()
            .map_err(|e| map_reqwest_error(&e))?;

        let status = response.status();
        let body = response
            .text()
            .map_err(|e| format!("Erreur de lecture reponse SoundCloud {context}: {e}"))?;
        let payload = self.parse_json_response(context, status, &body)?;

        if !status.is_success() {
            return Err(self.parse_api_error(context, status, &payload));
        }

        Ok(payload)
    }

    fn fetch_display_name(&self) -> Result<Option<String>, String> {
        let payload = self.fetch_me_payload()?;

        let display_name = payload
            .get("username")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .or_else(|| {
                payload
                    .get("full_name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_string)
            })
            .or_else(|| {
                payload
                    .get("permalink")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_string)
            });

        Ok(display_name)
    }

    fn fetch_me_payload(&self) -> Result<Value, String> {
        let me_url = format!("{SOUNDCLOUD_API_BASE}/me?client_id={}", self.client_id);
        self.api_get_json("/me", &me_url)
    }

    pub fn ensure_session_valid(&self) -> Result<Option<String>, String> {
        self.fetch_display_name()
    }

    pub fn http_client(&self) -> &Client {
        &self.client
    }

    pub fn get_download_tracks(
        &self,
        playlist_id: &str,
    ) -> Result<Vec<SoundcloudDownloadTrack>, String> {
        let track_items = if playlist_id.trim() == LIKES_PLAYLIST_ID {
            self.get_liked_track_items()?
        } else {
            self.get_playlist_track_items(playlist_id)?
        };

        let mut tracks: Vec<SoundcloudDownloadTrack> = Vec::new();
        for item in track_items {
            if let Some(track) = self.resolve_download_track(&item) {
                tracks.push(track);
            }
        }

        Ok(tracks)
    }

    pub fn get_playlists(&self) -> Result<Vec<PlaylistSummary>, String> {
        let mut all: Vec<PlaylistSummary> = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();

        self.collect_playlists_from_endpoint(
            "/me/playlists",
            &format!(
                "{SOUNDCLOUD_API_BASE}/me/playlists?limit=200&linked_partitioning=1&client_id={}",
                self.client_id
            ),
            &mut seen_ids,
            &mut all,
            true,
        )?;

        self.collect_playlists_from_endpoint(
            "/me/library/all",
            &format!(
                "{SOUNDCLOUD_API_BASE}/me/library/all?limit=200&linked_partitioning=1&client_id={}",
                self.client_id
            ),
            &mut seen_ids,
            &mut all,
            false,
        )?;

        let likes_count = self.fetch_likes_count().unwrap_or(0);
        if seen_ids.insert(LIKES_PLAYLIST_ID.to_string()) {
            all.push(PlaylistSummary {
                id: LIKES_PLAYLIST_ID.to_string(),
                title: LIKES_PLAYLIST_TITLE.to_string(),
                tracks: likes_count,
            });
        }

        all.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        Ok(all)
    }

    fn get_playlist_track_items(&self, playlist_id: &str) -> Result<Vec<Value>, String> {
        let playlist_id = playlist_id.trim();
        if playlist_id.is_empty() {
            return Ok(Vec::new());
        }

        let context = format!("/playlists/{playlist_id}");
        let detail_url = format!(
            "{SOUNDCLOUD_API_BASE}/playlists/{playlist_id}?representation=full&client_id={}",
            self.client_id
        );
        let payload = self.api_get_json(&context, &detail_url)?;

        let mut tracks: Vec<Value> = Vec::new();
        let mut seen_ids: HashSet<i64> = HashSet::new();

        let inline_tracks = payload
            .get("tracks")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for item in inline_tracks {
            if let Some(track) = extract_track_object(&item) {
                if let Some(track_id) = track_id_from_item(&track) {
                    if seen_ids.insert(track_id) {
                        tracks.push(track);
                    }
                }
            }
        }

        let declared_count = payload
            .get("track_count")
            .and_then(value_to_usize)
            .unwrap_or(tracks.len());

        if tracks.len() < declared_count {
            let fallback_url = format!(
                "{SOUNDCLOUD_API_BASE}/playlists/{playlist_id}/tracks?limit=200&linked_partitioning=1&client_id={}",
                self.client_id
            );
            match self.collect_track_items_from_collection(
                &format!("/playlists/{playlist_id}/tracks"),
                &fallback_url,
                MAX_PLAYLIST_PAGES,
            ) {
                Ok(extra_tracks) => {
                    for track in extra_tracks {
                        if let Some(track_id) = track_id_from_item(&track) {
                            if seen_ids.insert(track_id) {
                                tracks.push(track);
                            }
                        }
                    }
                }
                Err(err) if is_http_404_error(&err) => {}
                Err(err) => return Err(err),
            }
        }

        Ok(tracks)
    }

    fn get_liked_track_items(&self) -> Result<Vec<Value>, String> {
        let endpoints = vec![
            (
                "/me/likes/tracks",
                format!(
                    "{SOUNDCLOUD_API_BASE}/me/likes/tracks?limit=200&linked_partitioning=1&client_id={}",
                    self.client_id
                ),
            ),
            (
                "/me/likes",
                format!(
                    "{SOUNDCLOUD_API_BASE}/me/likes?limit=200&linked_partitioning=1&client_id={}",
                    self.client_id
                ),
            ),
            (
                "/me/track_likes",
                format!(
                    "{SOUNDCLOUD_API_BASE}/me/track_likes?limit=200&linked_partitioning=1&client_id={}",
                    self.client_id
                ),
            ),
        ];

        let mut first_success: Option<Vec<Value>> = None;

        for (context, url) in endpoints {
            match self.collect_track_items_from_collection(context, &url, MAX_LIKED_TRACK_PAGES) {
                Ok(items) if !items.is_empty() => return Ok(items),
                Ok(items) => {
                    if first_success.is_none() {
                        first_success = Some(items);
                    }
                }
                Err(err) if is_http_404_error(&err) => continue,
                Err(err) => return Err(err),
            }
        }

        Ok(first_success.unwrap_or_default())
    }

    fn collect_track_items_from_collection(
        &self,
        context: &str,
        first_url: &str,
        max_pages: usize,
    ) -> Result<Vec<Value>, String> {
        let mut out: Vec<Value> = Vec::new();
        let mut seen_ids: HashSet<i64> = HashSet::new();
        let mut pages = 0_usize;
        let mut next_url = Some(first_url.to_string());

        while let Some(url) = next_url {
            pages += 1;
            if pages > max_pages {
                break;
            }

            let payload = self.api_get_json(context, &url)?;
            let items = payload
                .get("collection")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            for item in items {
                if let Some(track) = extract_track_object(&item) {
                    if let Some(track_id) = track_id_from_item(&track) {
                        if seen_ids.insert(track_id) {
                            out.push(track);
                        }
                    }
                }
            }

            next_url = payload
                .get("next_href")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|next| !next.is_empty())
                .map(|next| {
                    let absolute = if next.starts_with("http://") || next.starts_with("https://") {
                        next.to_string()
                    } else {
                        format!("{SOUNDCLOUD_API_BASE}{next}")
                    };
                    self.with_client_id(&absolute)
                });
        }

        Ok(out)
    }

    fn fetch_track_payload(&self, track_id: i64) -> Result<Value, String> {
        let track_url = format!(
            "{SOUNDCLOUD_API_BASE}/tracks/{track_id}?client_id={}",
            self.client_id
        );
        self.api_get_json(&format!("/tracks/{track_id}"), &track_url)
    }

    fn resolve_transcoding_url(
        &self,
        track_id: i64,
        transcoding_url: &str,
    ) -> Result<String, String> {
        let payload = self.api_get_json(
            &format!("/tracks/{track_id}/transcoding"),
            &self.with_client_id(transcoding_url),
        )?;
        payload
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(str::to_string)
            .ok_or_else(|| {
                format!("Flux SoundCloud invalide pour le titre {track_id}: URL de stream vide.")
            })
    }

    fn resolve_progressive_stream(
        &self,
        track_id: i64,
        track_payload: &Value,
    ) -> Result<(String, String), String> {
        let transcodings = track_payload
            .pointer("/media/transcodings")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        if transcodings.is_empty() {
            return Err("Aucun flux audio disponible sur ce titre.".to_string());
        }

        let mut fallback_protocol: Option<String> = None;

        for transcoding in transcodings {
            let url = transcoding
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if url.is_empty() {
                continue;
            }

            let protocol = transcoding
                .pointer("/format/protocol")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let mime_type = transcoding
                .pointer("/format/mime_type")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");

            if fallback_protocol.is_none() {
                fallback_protocol = Some(protocol.to_string());
            }

            if !protocol.eq_ignore_ascii_case("progressive") {
                continue;
            }

            let extension = extension_from_mime(mime_type).to_string();
            let stream_url = self.resolve_transcoding_url(track_id, url)?;
            return Ok((stream_url, extension));
        }

        if fallback_protocol
            .as_deref()
            .map(|p| p.eq_ignore_ascii_case("hls"))
            .unwrap_or(false)
        {
            Err("Flux HLS uniquement (pas de telechargement direct).".to_string())
        } else {
            Err("Aucun flux progressif disponible pour ce titre.".to_string())
        }
    }

    fn resolve_download_track(&self, item: &Value) -> Option<SoundcloudDownloadTrack> {
        let mut track_payload = extract_track_object(item)?;
        let track_id = track_id_from_item(&track_payload)?;

        let has_transcodings = track_payload
            .pointer("/media/transcodings")
            .and_then(Value::as_array)
            .map(|arr| !arr.is_empty())
            .unwrap_or(false);
        let has_title = has_non_empty_str(track_payload.get("title"));
        let has_artist = has_non_empty_str(track_payload.pointer("/user/username"))
            || has_non_empty_str(track_payload.pointer("/user/permalink"));

        if !has_transcodings || !has_title || !has_artist {
            if let Ok(full_track) = self.fetch_track_payload(track_id) {
                track_payload = full_track;
            }
        }

        let title = track_title_from_item(&track_payload);
        let artist = track_artist_from_item(&track_payload);

        let (download_url, extension, error) =
            match self.resolve_progressive_stream(track_id, &track_payload) {
                Ok((url, ext)) => (Some(url), ext, None),
                Err(err) => (None, "mp3".to_string(), Some(err)),
            };

        Some(SoundcloudDownloadTrack {
            id: track_id,
            title,
            artist,
            album: track_album_from_item(&track_payload),
            album_artist: track_album_artist_from_item(&track_payload),
            genre: track_genre_from_item(&track_payload),
            label: track_label_from_item(&track_payload),
            isrc: track_isrc_from_item(&track_payload),
            year: track_year_from_item(&track_payload),
            track_number: track_number_from_item(&track_payload),
            total_tracks: track_total_tracks_from_item(&track_payload),
            disc_number: track_disc_number_from_item(&track_payload),
            artwork_url: track_artwork_url_from_item(&track_payload),
            permalink_url: track_permalink_url_from_item(&track_payload),
            download_url,
            extension,
            error,
        })
    }

    fn collect_playlists_from_endpoint(
        &self,
        context: &str,
        first_url: &str,
        seen_ids: &mut HashSet<String>,
        out: &mut Vec<PlaylistSummary>,
        skip_if_not_found: bool,
    ) -> Result<(), String> {
        let mut next_url = Some(first_url.to_string());
        let mut pages = 0_usize;

        while let Some(url) = next_url {
            pages += 1;
            if pages > MAX_PLAYLIST_PAGES {
                break;
            }

            let payload = match self.api_get_json(context, &url) {
                Ok(value) => value,
                Err(err) if skip_if_not_found && is_http_404_error(&err) => {
                    // Some SoundCloud accounts return 404 on /me/playlists.
                    return Ok(());
                }
                Err(err) => return Err(err),
            };
            let items = payload
                .get("collection")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            for item in items {
                if let Some(playlist) = playlist_from_item(&item) {
                    if seen_ids.insert(playlist.id.clone()) {
                        out.push(playlist);
                    }
                }
            }

            next_url = payload
                .get("next_href")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|next| !next.is_empty())
                .map(|next| {
                    let absolute = if next.starts_with("http://") || next.starts_with("https://") {
                        next.to_string()
                    } else {
                        format!("{SOUNDCLOUD_API_BASE}{next}")
                    };
                    self.with_client_id(&absolute)
                });
        }

        Ok(())
    }

    fn fetch_likes_count(&self) -> Result<usize, String> {
        if let Ok(me_payload) = self.fetch_me_payload() {
            if let Some(count) = likes_count_from_me(&me_payload) {
                return Ok(count);
            }
        }

        let endpoints = vec![
            (
                "/me/likes/tracks",
                format!(
                    "{SOUNDCLOUD_API_BASE}/me/likes/tracks?limit=200&linked_partitioning=1&client_id={}",
                    self.client_id
                ),
            ),
            (
                "/me/likes",
                format!(
                    "{SOUNDCLOUD_API_BASE}/me/likes?limit=200&linked_partitioning=1&client_id={}",
                    self.client_id
                ),
            ),
            (
                "/me/track_likes",
                format!(
                    "{SOUNDCLOUD_API_BASE}/me/track_likes?limit=200&linked_partitioning=1&client_id={}",
                    self.client_id
                ),
            ),
        ];

        let mut first_success: Option<usize> = None;
        for (context, url) in endpoints {
            match self.count_collection_items(context, &url, MAX_LIKES_COUNT_PAGES) {
                Ok(total) if total > 0 => return Ok(total),
                Ok(total) => {
                    if first_success.is_none() {
                        first_success = Some(total);
                    }
                }
                Err(err) if is_http_404_error(&err) => continue,
                Err(err) => return Err(err),
            }
        }

        Ok(first_success.unwrap_or(0))
    }

    fn count_collection_items(
        &self,
        context: &str,
        first_url: &str,
        max_pages: usize,
    ) -> Result<usize, String> {
        let mut total = 0_usize;
        let mut pages = 0_usize;
        let mut next_url = Some(first_url.to_string());

        while let Some(url) = next_url {
            pages += 1;
            if pages > max_pages {
                break;
            }

            let payload = self.api_get_json(context, &url)?;
            let items = payload
                .get("collection")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            total += items.len();

            next_url = payload
                .get("next_href")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|next| !next.is_empty())
                .map(|next| {
                    let absolute = if next.starts_with("http://") || next.starts_with("https://") {
                        next.to_string()
                    } else {
                        format!("{SOUNDCLOUD_API_BASE}{next}")
                    };
                    self.with_client_id(&absolute)
                });
        }

        Ok(total)
    }
}

fn parse_json_with_fallback(body: &str) -> Option<Value> {
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        return Some(value);
    }

    let start = body.find('{')?;
    let end = body.rfind('}')?;
    if end <= start {
        return None;
    }

    serde_json::from_str::<Value>(&body[start..=end]).ok()
}

fn playlist_from_item(item: &Value) -> Option<PlaylistSummary> {
    let source = item
        .get("playlist")
        .filter(|value| value.is_object())
        .unwrap_or(item);

    let id = source
        .get("id")
        .and_then(Value::as_i64)
        .map(|value| value.to_string())
        .or_else(|| source.get("id").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    if id.is_empty() {
        return None;
    }

    let title = source
        .get("title")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| "Sans titre".to_string());

    let tracks = source
        .get("track_count")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .or_else(|| source.get("tracks").and_then(Value::as_array).map(Vec::len))
        .unwrap_or(0);

    Some(PlaylistSummary { id, title, tracks })
}

fn extract_id_after_key(source: &str, key: &str) -> Option<String> {
    let start = source.find(key)? + key.len();
    let mut id = String::new();

    for ch in source[start..].chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            id.push(ch);
        } else {
            break;
        }
    }

    if id.len() >= 16 {
        Some(id)
    } else {
        None
    }
}

fn is_http_404_error(error: &str) -> bool {
    error.contains("(HTTP 404)")
}

fn likes_count_from_me(payload: &Value) -> Option<usize> {
    for key in [
        "likes_count",
        "favorites_count",
        "public_likes_count",
        "public_favorites_count",
    ] {
        if let Some(value) = payload.get(key) {
            if let Some(number) = value.as_u64() {
                return Some(number as usize);
            }
            if let Some(number) = value.as_i64() {
                if number >= 0 {
                    return Some(number as usize);
                }
            }
            if let Some(raw) = value.as_str() {
                if let Ok(number) = raw.trim().parse::<usize>() {
                    return Some(number);
                }
            }
        }
    }
    None
}

fn value_to_usize(value: &Value) -> Option<usize> {
    if let Some(number) = value.as_u64() {
        return Some(number as usize);
    }
    if let Some(number) = value.as_i64() {
        if number >= 0 {
            return Some(number as usize);
        }
    }
    value
        .as_str()
        .and_then(|raw| raw.trim().parse::<usize>().ok())
}

fn extract_track_object(item: &Value) -> Option<Value> {
    if let Some(track) = item.get("track").filter(|track| track.is_object()) {
        return Some(track.clone());
    }
    if let Some(origin) = item.get("origin").filter(|origin| origin.is_object()) {
        if is_likely_track_object(origin) {
            return Some(origin.clone());
        }
    }
    if item.is_object() && is_likely_track_object(item) {
        return Some(item.clone());
    }
    None
}

fn is_likely_track_object(value: &Value) -> bool {
    if track_id_from_item(value).is_none() {
        return false;
    }

    if let Some(kind) = value
        .get("kind")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|kind| !kind.is_empty())
    {
        if kind.eq_ignore_ascii_case("playlist")
            || kind.eq_ignore_ascii_case("album")
            || kind.eq_ignore_ascii_case("station")
        {
            return false;
        }
    }

    has_non_empty_str(value.get("title"))
        || value.pointer("/media/transcodings").is_some()
        || value.get("duration").and_then(Value::as_i64).unwrap_or(0) > 0
}

fn has_non_empty_str(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .is_some_and(|text| !text.is_empty())
}

fn track_id_from_item(item: &Value) -> Option<i64> {
    item.get("id")
        .and_then(Value::as_i64)
        .filter(|id| *id > 0)
        .or_else(|| {
            item.get("id")
                .and_then(Value::as_str)
                .and_then(|raw| raw.trim().parse::<i64>().ok())
                .filter(|id| *id > 0)
        })
}

fn track_title_from_item(item: &Value) -> String {
    item.get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            let id = track_id_from_item(item).unwrap_or(0);
            if id > 0 {
                format!("track-{id}")
            } else {
                "track".to_string()
            }
        })
}

fn track_artist_from_item(item: &Value) -> String {
    item.pointer("/user/username")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|artist| !artist.is_empty())
        .map(str::to_string)
        .or_else(|| {
            item.pointer("/user/permalink")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|artist| !artist.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "Unknown Artist".to_string())
}

fn track_album_from_item(item: &Value) -> Option<String> {
    item.pointer("/publisher_metadata/album_title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|album| !album.is_empty())
        .map(str::to_string)
}

fn track_album_artist_from_item(item: &Value) -> Option<String> {
    item.pointer("/publisher_metadata/artist")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| {
            item.pointer("/user/username")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
}

fn track_genre_from_item(item: &Value) -> Option<String> {
    item.get("genre")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|genre| !genre.is_empty())
        .map(str::to_string)
}

fn track_label_from_item(item: &Value) -> Option<String> {
    item.get("label_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| {
            item.pointer("/publisher_metadata/p_line")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
}

fn track_isrc_from_item(item: &Value) -> Option<String> {
    item.pointer("/publisher_metadata/isrc")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn track_number_from_item(item: &Value) -> Option<u32> {
    item.get("track_number")
        .and_then(value_to_u32)
        .or_else(|| {
            item.pointer("/publisher_metadata/track_number")
                .and_then(value_to_u32)
        })
        .filter(|value| *value > 0)
}

fn track_total_tracks_from_item(item: &Value) -> Option<u32> {
    item.pointer("/publisher_metadata/total_tracks")
        .and_then(value_to_u32)
        .filter(|value| *value > 0)
}

fn track_disc_number_from_item(item: &Value) -> Option<u32> {
    item.get("disc_number")
        .and_then(value_to_u32)
        .or_else(|| {
            item.pointer("/publisher_metadata/disc_number")
                .and_then(value_to_u32)
        })
        .filter(|value| *value > 0)
}

fn track_permalink_url_from_item(item: &Value) -> Option<String> {
    item.get("permalink_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
}

fn track_year_from_item(item: &Value) -> Option<i32> {
    if let Some(year_value) = item.get("release_year") {
        if let Some(year) = parse_year_value(year_value) {
            return Some(year);
        }
    }

    for key in [
        "release_date",
        "display_date",
        "created_at",
        "last_modified",
    ] {
        if let Some(raw) = item.get(key).and_then(Value::as_str) {
            if let Some(year) = parse_year_from_text(raw) {
                return Some(year);
            }
        }
    }

    None
}

fn track_artwork_url_from_item(item: &Value) -> Option<String> {
    let url = item
        .get("artwork_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
        .or_else(|| {
            item.pointer("/user/avatar_url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|url| !url.is_empty())
                .map(str::to_string)
        })?;

    Some(upgrade_artwork_url(&url))
}

fn upgrade_artwork_url(url: &str) -> String {
    for size in ["-large.", "-t200x200.", "-t300x300.", "-crop.", "-tiny."] {
        if url.contains(size) {
            return url.replace(size, "-t500x500.");
        }
    }
    url.to_string()
}

fn parse_year_value(value: &Value) -> Option<i32> {
    if let Some(year) = value.as_i64() {
        return normalize_year(year as i32);
    }
    if let Some(year) = value.as_u64() {
        return normalize_year(year as i32);
    }
    value.as_str().and_then(parse_year_from_text)
}

fn parse_year_from_text(raw: &str) -> Option<i32> {
    let trimmed = raw.trim();
    if trimmed.len() < 4 {
        return None;
    }
    let head = &trimmed[0..4];
    if !head.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let year = head.parse::<i32>().ok()?;
    normalize_year(year)
}

fn normalize_year(year: i32) -> Option<i32> {
    if (1900..=2100).contains(&year) {
        Some(year)
    } else {
        None
    }
}

fn value_to_u32(value: &Value) -> Option<u32> {
    if let Some(number) = value.as_u64() {
        return Some(number as u32);
    }
    if let Some(number) = value.as_i64() {
        if number >= 0 {
            return Some(number as u32);
        }
    }
    value
        .as_str()
        .and_then(|raw| raw.trim().parse::<u32>().ok())
}

fn extension_from_mime(mime_type: &str) -> &'static str {
    let normalized = mime_type.to_lowercase();
    if normalized.contains("mpeg") || normalized.contains("mp3") {
        "mp3"
    } else if normalized.contains("mp4") || normalized.contains("aac") {
        "m4a"
    } else if normalized.contains("ogg") || normalized.contains("opus") {
        "opus"
    } else {
        "mp3"
    }
}
