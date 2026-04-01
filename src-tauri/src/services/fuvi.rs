use reqwest::cookie::CookieStore;
use std::collections::HashSet;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use regex::Regex;
use reqwest::blocking::Client;
use reqwest::cookie::Jar;
use reqwest::header::{HeaderValue, ACCEPT, CONTENT_TYPE, ORIGIN, REFERER, USER_AGENT};
use reqwest::Url;
use serde_json::{json, Value};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

use crate::config::AppPaths;
use crate::cookies::{client_and_jar_with_cookies, Provider};
use crate::utils::{compact_json, header_value, map_reqwest_error, value_to_i64, value_to_string};

pub const FUVI_BASE_URL: &str = "https://music.fuvi-clan.com";
pub const FUVI_EXTENDED_SUFFIX: &str = "Extended Mix By Fuvi Clan";

#[derive(Clone)]
pub struct FuviPlaylist {
    pub id: String,
    pub title: String,
    pub tracks: usize,
    pub raw: Value,
}

#[derive(Clone)]
pub struct FuviExtendedEntry {
    pub index: usize,
    pub artist: String,
    pub track_name: String,
    pub status: String,
    pub track_id: Option<i64>,
    pub fulltitle: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct FuviExtendedPlan {
    pub playlist: String,
    pub playlist_id: Option<String>,
    pub source_tracks: usize,
    pub addable: usize,
    pub already_present: usize,
    pub not_found: usize,
    pub errors: usize,
    pub entries: Vec<FuviExtendedEntry>,
}

pub struct FuviService {
    pub client: Client,
    pub jar: Arc<Jar>,
    pub base_url: Url,
}

impl FuviService {
    pub fn open(paths: &AppPaths) -> Result<Self, String> {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            USER_AGENT,
            header_value("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")?,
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
            base_url: Url::parse(FUVI_BASE_URL).map_err(|e| e.to_string())?,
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
                            .map(|v| v.into_owned())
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

    pub fn get_playlists(&self) -> Result<Vec<FuviPlaylist>, String> {
        let response = self
            .client
            .get(format!("{FUVI_BASE_URL}/downloadlist/all"))
            .header(ACCEPT, "application/json")
            .send()
            .map_err(|e| map_reqwest_error(&e))?;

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
        for p in raw {
            let id = p.get("id").map(value_to_string).unwrap_or_default();
            if id.is_empty() {
                continue;
            }
            let tracks = p
                .get("downloads")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0);
            playlists.push(FuviPlaylist {
                id,
                title: p
                    .get("title")
                    .map(value_to_string)
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or_else(|| "Sans titre".to_string()),
                tracks,
                raw: p,
            });
        }

        playlists.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        Ok(playlists)
    }

    pub fn ensure_session_valid(&self) -> Result<usize, String> {
        self.get_playlists().map(|p| p.len())
    }

    pub fn find_playlist<'a>(
        playlists: &'a [FuviPlaylist],
        playlist_id: &str,
    ) -> Option<&'a FuviPlaylist> {
        playlists.iter().find(|p| p.id.trim() == playlist_id.trim())
    }

    pub fn create_playlist(&self, name: &str) -> Result<bool, String> {
        let request = self
            .client
            .post(format!("{FUVI_BASE_URL}/downloadlist/add/list"))
            .header(ACCEPT, "application/json")
            .header(CONTENT_TYPE, "application/json")
            .json(&json!({ "list_name": name, "public": false }));

        let response = self
            .with_xsrf(request)
            .send()
            .map_err(|e| map_reqwest_error(&e))?;

        Ok(response.status().is_success())
    }

    pub fn get_download_url(&self, track_id: i64, fmt: &str) -> Result<Value, String> {
        let request = self
            .client
            .get(format!("{FUVI_BASE_URL}/download/{fmt}/{track_id}"))
            .header(ACCEPT, "application/json");
        let response = self
            .with_xsrf(request)
            .send()
            .map_err(|e| map_reqwest_error(&e))?;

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
            .filter(|w| w.len() > 2)
            .map(|w| w.to_string())
            .collect();
        if !artist_words.is_empty() && !artist_words.iter().any(|w| norm_full.contains(w)) {
            return false;
        }

        let cleaned_title = Regex::new(r"\(.*?\)|\[.*?\]")
            .map(|re| re.replace_all(track_name, "").to_string())
            .unwrap_or_else(|_| track_name.to_string());
        let main_track = if cleaned_title.trim().is_empty() {
            track_name
        } else {
            cleaned_title.trim()
        };

        let track_words: Vec<String> = Self::normalize(main_track)
            .split_whitespace()
            .filter(|w| w.len() > 2 || w.chars().all(|c| c.is_ascii_digit()))
            .map(|w| w.to_string())
            .collect();

        if track_words.is_empty() {
            return true;
        }

        track_words.iter().all(|w| norm_full.contains(w))
    }

    pub fn find_extended_track(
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
            .map_err(|e| map_reqwest_error(&e))?;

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
            if !title
                .to_lowercase()
                .contains(&FUVI_EXTENDED_SUFFIX.to_lowercase())
            {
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

    pub fn add_track_to_playlist(
        &self,
        list_id: i64,
        track_id: i64,
    ) -> Result<(bool, String), String> {
        let request = self
            .client
            .post(format!("{FUVI_BASE_URL}/downloadlist/add/track"))
            .header(ACCEPT, "application/json")
            .header(CONTENT_TYPE, "application/json")
            .json(&json!({ "id": list_id, "track": track_id }));

        let response = self
            .with_xsrf(request)
            .send()
            .map_err(|e| map_reqwest_error(&e))?;

        let status = response.status();
        let payload = response.json::<Value>().unwrap_or_else(
            |_| json!({ "success": false, "message": format!("HTTP {}", status.as_u16()) }),
        );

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
        if lower.contains("already")
            || compact_json(&payload)
                .to_lowercase()
                .contains("alreadyexist")
        {
            return Ok((false, "already".to_string()));
        }

        Ok((false, message))
    }

    pub fn resolve_target_playlist(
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
            .find(|p| p.title == new_playlist_name)
            .ok_or_else(|| "Playlist creee mais introuvable apres rafraichissement".to_string())
    }

    pub fn build_extended_plan(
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
            for d in downloads {
                let id = d.get("id").map(value_to_i64).unwrap_or(0);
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

        log(&format!(
            "Pre-analyse Fuvi sur {} titres...",
            track_pairs.len()
        ));

        for (i, (track_name, artist)) in track_pairs.iter().enumerate() {
            match self.find_extended_track(track_name, artist) {
                Ok(Some((track_id, fulltitle))) => {
                    if seen_ids.contains(&track_id) {
                        already_present += 1;
                        entries.push(FuviExtendedEntry {
                            index: i + 1,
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
                            index: i + 1,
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
                        index: i + 1,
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
                        index: i + 1,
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

    pub fn extended_plan_overview(plan: &FuviExtendedPlan, sample_size: usize) -> Value {
        let sample: Vec<Value> = plan
            .entries
            .iter()
            .take(sample_size)
            .map(|e| {
                json!({
                    "index": e.index,
                    "artist": e.artist,
                    "track_name": e.track_name,
                    "status": e.status,
                    "track_id": e.track_id,
                    "fulltitle": e.fulltitle,
                    "error": e.error,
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

    pub fn apply_extended_plan(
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
                Ok((false, ref msg)) if msg == "already" => {
                    skipped += 1;
                    log(&format!("Deja presente: {fulltitle}"));
                }
                Ok((false, msg)) => {
                    apply_errors += 1;
                    log(&format!("Erreur: {msg} ({fulltitle})"));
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
