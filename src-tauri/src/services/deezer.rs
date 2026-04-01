use std::collections::HashMap;
use std::thread;
use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::header::{ACCEPT, CONTENT_TYPE, ORIGIN, REFERER, USER_AGENT};
use serde::Serialize;
use serde_json::{json, Value};

use std::sync::Arc;

use crate::config::AppPaths;
use crate::cookies::{REQUEST_RETRIES, REQUEST_RETRY_BACKOFF_SECONDS};
use crate::deezer_arl::load_arl;
use crate::http::build_http_client;
use crate::utils::{extract_year, header_value, map_reqwest_error, value_to_i64, value_to_string};

pub const DEEZER_GATEWAY_URL: &str = "https://www.deezer.com/ajax/gw-light.php";

#[derive(Clone)]
pub struct DeezerPlaylist {
    pub id: String,
    pub title: String,
    pub tracks: usize,
}

#[derive(Clone)]
pub struct DeezerTrackWithYear {
    pub id: i64,
    pub year: String,
}

#[derive(Clone)]
pub struct DeezerSplitTarget {
    pub key: String,
    pub title: String,
    pub tracks: usize,
    pub track_ids: Vec<i64>,
    pub exists: bool,
    pub playlist_id: Option<String>,
}

#[derive(Clone)]
pub struct DeezerSplitPlan {
    pub source: String,
    pub mode: String,
    pub total_tracks: usize,
    pub groups: usize,
    pub unknown_count: usize,
    pub existing_playlists_total: usize,
    pub new_playlists_needed: usize,
    pub targets: Vec<DeezerSplitTarget>,
}

#[derive(Clone, Serialize)]
pub struct DeezerDeleteTarget {
    pub id: String,
    pub title: String,
    pub tracks: usize,
}

#[derive(Clone)]
pub struct DeezerDeletePlan {
    pub total_playlists: usize,
    pub selected_count: usize,
    pub targets: Vec<DeezerDeleteTarget>,
    pub missing_ids: Vec<String>,
}

pub struct DeezerService {
    client: Client,
    token_cache: Option<String>,
}

impl DeezerService {
    pub fn open(paths: &AppPaths) -> Result<Self, String> {
        let arl = load_arl(paths)
            .ok_or_else(|| "ARL Deezer non configure. Ajoute ton ARL dans les parametres.".to_string())?;

        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            USER_AGENT,
            header_value("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")?,
        );
        headers.insert(ACCEPT, header_value("application/json, text/plain, */*")?);
        headers.insert(CONTENT_TYPE, header_value("application/json")?);
        headers.insert(REFERER, header_value("https://www.deezer.com/")?);
        headers.insert(ORIGIN, header_value("https://www.deezer.com")?);

        let jar = Arc::new(reqwest::cookie::Jar::default());
        let url: reqwest::Url = "https://www.deezer.com/".parse().expect("static URL");
        jar.add_cookie_str(
            &format!("arl={}; Domain=.deezer.com; Path=/", arl.trim()),
            &url,
        );

        let client = build_http_client(headers, jar)?;

        Ok(Self {
            client,
            token_cache: None,
        })
    }

    pub fn ensure_session_valid(&mut self) -> Result<i64, String> {
        let (user_id, check_form) = self.get_user_data()?;
        if !check_form.is_empty() {
            self.token_cache = Some(check_form);
        }
        if user_id <= 0 {
            return Err("user_id=0 -- ARL Deezer expire ?".to_string());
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
            if let Some(p) = params {
                req = req.query(p);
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
        let text = response.text().map_err(|e| {
            format!(
                "Erreur de lecture HTTP ({context}): {}",
                map_reqwest_error(&e)
            )
        })?;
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
        use crate::utils::{compact_json, json_truthy};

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
            return Err(format!(
                "Erreur API Deezer {method} (HTTP {}).",
                status.as_u16()
            ));
        }

        let payload = self.parse_gateway_json(response, method)?;
        if let Some(error) = payload.get("error").filter(|v| json_truthy(v)) {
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

    pub fn get_playlists(&mut self) -> Result<Vec<DeezerPlaylist>, String> {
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
            let id = item
                .get("PLAYLIST_ID")
                .map(value_to_string)
                .unwrap_or_default();
            if id.is_empty() {
                continue;
            }
            playlists.push(DeezerPlaylist {
                id,
                title: item
                    .get("TITLE")
                    .map(value_to_string)
                    .filter(|v| !v.trim().is_empty())
                    .unwrap_or_else(|| "Sans titre".to_string()),
                tracks: item.get("NB_SONG").map(value_to_i64).unwrap_or(0).max(0) as usize,
            });
        }

        playlists.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        Ok(playlists)
    }

    pub fn find_playlist<'a>(
        playlists: &'a [DeezerPlaylist],
        playlist_id: &str,
    ) -> Option<&'a DeezerPlaylist> {
        playlists.iter().find(|p| p.id.trim() == playlist_id.trim())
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

    pub fn get_track_pairs(&mut self, playlist_id: &str) -> Result<Vec<(String, String)>, String> {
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

    pub fn get_tracks_with_year(
        &mut self,
        playlist_id: &str,
    ) -> Result<Vec<DeezerTrackWithYear>, String> {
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
                song.get("ART_NAME")
                    .map(value_to_string)
                    .unwrap_or_default(),
            ));
        }

        let mut dates: HashMap<i64, String> = HashMap::new();
        let ids: Vec<i64> = raw_tracks.iter().map(|(id, _, _)| *id).collect();
        for chunk in ids.chunks(50) {
            let result = self.api("song.getListData", json!({ "sng_ids": chunk }))?;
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
                let year = extract_year(if !physical.is_empty() {
                    &physical
                } else {
                    &digital
                });
                dates.insert(sid, year);
            }

            thread::sleep(Duration::from_millis(200));
        }

        let tracks = raw_tracks
            .into_iter()
            .map(|(id, _, _)| DeezerTrackWithYear {
                id,
                year: dates
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| "Inconnue".to_string()),
            })
            .collect();

        Ok(tracks)
    }

    pub fn create_playlist(&mut self, title: &str) -> Result<String, String> {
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

    pub fn delete_playlist(&mut self, playlist_id: &str) -> Result<bool, String> {
        let result = self.api(
            "playlist.delete",
            json!({ "playlist_id": playlist_id.parse::<i64>().unwrap_or(0) }),
        )?;

        if let Some(b) = result.as_bool() {
            return Ok(b);
        }
        if result.is_number() || result.is_string() {
            let norm = value_to_string(&result).to_lowercase();
            return Ok(!norm.trim().is_empty() && norm != "0" && norm != "false");
        }
        Ok(true)
    }

    pub fn add_tracks_to_playlist(
        &mut self,
        playlist_id: &str,
        track_ids: &[i64],
    ) -> Result<(), String> {
        for chunk in track_ids.chunks(50) {
            let songs: Vec<Value> = chunk.iter().map(|id| json!([id, 0])).collect();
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

    pub fn build_delete_plan(
        playlists: &[DeezerPlaylist],
        playlist_ids: &[String],
    ) -> DeezerDeletePlan {
        use std::collections::HashSet;

        let mut normalized_ids: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for raw_id in playlist_ids {
            let id = raw_id.trim().to_string();
            if id.is_empty() || seen.contains(&id) {
                continue;
            }
            seen.insert(id.clone());
            normalized_ids.push(id);
        }

        let mut by_id: HashMap<String, &DeezerPlaylist> = HashMap::new();
        for p in playlists {
            by_id.insert(p.id.clone(), p);
        }

        let mut targets: Vec<DeezerDeleteTarget> = Vec::new();
        let mut missing_ids: Vec<String> = Vec::new();
        for id in normalized_ids {
            if let Some(p) = by_id.get(&id) {
                targets.push(DeezerDeleteTarget {
                    id: p.id.clone(),
                    title: p.title.clone(),
                    tracks: p.tracks,
                });
            } else {
                missing_ids.push(id);
            }
        }

        DeezerDeletePlan {
            total_playlists: playlists.len(),
            selected_count: targets.len() + missing_ids.len(),
            targets,
            missing_ids,
        }
    }

    pub fn apply_delete_plan(&mut self, plan: &DeezerDeletePlan, log: &dyn Fn(&str)) -> Value {
        let mut deleted: Vec<Value> = Vec::new();
        let mut failed: Vec<Value> = Vec::new();

        for (i, target) in plan.targets.iter().enumerate() {
            let title = target.title.clone();
            let id = target.id.clone();
            match self.delete_playlist(&id) {
                Ok(true) => {
                    deleted.push(json!({ "id": id, "title": title }));
                    log(&format!(
                        "[{}/{}] Supprimee: {} ({})",
                        i + 1,
                        plan.targets.len(),
                        title,
                        id
                    ));
                }
                Ok(false) => {
                    failed.push(json!({
                        "id": id,
                        "title": title,
                        "error": "Suppression refusee par Deezer.",
                    }));
                    log(&format!(
                        "[{}/{}] Echec suppression: {} ({})",
                        i + 1,
                        plan.targets.len(),
                        title,
                        id
                    ));
                }
                Err(err) => {
                    failed.push(json!({ "id": id, "title": title, "error": err }));
                    log(&format!(
                        "[{}/{}] Echec suppression: {} ({}) -> {}",
                        i + 1,
                        plan.targets.len(),
                        title,
                        id,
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

    pub fn build_split_plan(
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
        for p in self.get_playlists()? {
            if !p.title.trim().is_empty() {
                existing.insert(p.title.clone(), p.id.clone());
            }
        }

        let mut keys: Vec<String> = groups.keys().cloned().collect();
        keys.sort();

        let mut targets: Vec<DeezerSplitTarget> = Vec::new();
        for key in keys {
            let target_title = format!("{} {}", prefix, key);
            let source_tracks = groups.get(&key).cloned().unwrap_or_default();
            let ids: Vec<i64> = source_tracks.iter().map(|t| t.id).collect();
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
        let new_playlists_needed = targets.iter().filter(|t| !t.exists).count();

        Ok(DeezerSplitPlan {
            source: source_title.to_string(),
            mode: if by_decade {
                "decade".to_string()
            } else {
                "year".to_string()
            },
            total_tracks: targets.iter().map(|t| t.tracks).sum::<usize>() + unknown_count,
            groups: groups_count,
            unknown_count,
            existing_playlists_total: existing.len(),
            new_playlists_needed,
            targets,
        })
    }

    pub fn split_plan_overview(plan: &DeezerSplitPlan) -> Value {
        let targets: Vec<Value> = plan
            .targets
            .iter()
            .map(|t| {
                json!({
                    "title": t.title,
                    "tracks": t.tracks,
                    "exists": t.exists,
                    "playlist_id": t.playlist_id,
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

    pub fn apply_split_plan(&mut self, plan: &mut DeezerSplitPlan, log: &dyn Fn(&str)) -> Value {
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
                skipped_due_quota.push(json!({ "title": title, "tracks": track_ids.len() }));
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
                            skipped_due_quota
                                .push(json!({ "title": title, "tracks": track_ids.len() }));
                            log(&format!(
                                "Quota Deezer atteint. Creation stoppee: {}",
                                title
                            ));
                            continue;
                        }
                        skipped_due_quota.push(
                            json!({ "title": title, "tracks": track_ids.len(), "error": err }),
                        );
                        log(&format!("Erreur creation playlist {}: {}", title, err));
                        continue;
                    }
                }
            }

            if let Some(target_id) = playlist_id {
                match self.add_tracks_to_playlist(&target_id, &track_ids) {
                    Ok(()) => {
                        log(&format!(
                            "{} titres ajoutes dans '{}'",
                            track_ids.len(),
                            title
                        ));
                        updated.push(json!({ "title": title, "tracks": track_ids.len() }));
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
