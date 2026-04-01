use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

use id3::frame::{Comment, Picture, PictureType};
use id3::{Tag, TagLike, Version};
use reqwest::header::CONTENT_TYPE;
use serde_json::{json, Value};

use crate::config::AppPaths;
use crate::deezer_arl::{load_arl, DeezerArlClient, DeezerArlTrack};
use crate::http::download_to_file;
use crate::services::fuvi::{FuviPlaylist, FuviService};
use crate::services::soundcloud::{SoundcloudDownloadTrack, SoundcloudService};
use crate::utils::{
    map_reqwest_error, payload_bool, payload_str, sanitize_filename, sanitize_path_segment,
    to_rel_path, value_to_i64, value_to_string,
};

fn resolve_playlist_name(raw_title: &str) -> String {
    if raw_title.trim().is_empty() {
        "playlist".to_string()
    } else {
        raw_title.trim().to_string()
    }
}

fn count_local_files(folder: &Path) -> usize {
    if folder.is_dir() {
        fs::read_dir(&folder)
            .ok()
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter_map(|e| e.file_type().ok())
                    .filter(|t| t.is_file())
                    .count()
            })
            .unwrap_or(0)
    } else {
        0
    }
}

fn infer_image_mime_from_url(url: &str) -> String {
    let lower = url.to_lowercase();
    if lower.contains(".png") {
        "image/png".to_string()
    } else if lower.contains(".webp") {
        "image/webp".to_string()
    } else if lower.contains(".gif") {
        "image/gif".to_string()
    } else {
        "image/jpeg".to_string()
    }
}

fn fetch_cover_picture(
    client: &reqwest::blocking::Client,
    artwork_url: &str,
) -> Result<Picture, String> {
    let response = client
        .get(artwork_url)
        .send()
        .map_err(|e| map_reqwest_error(&e))?;

    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "Impossible de telecharger la pochette (HTTP {}).",
            status.as_u16()
        ));
    }

    let mime_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|raw| raw.split(';').next().unwrap_or("").trim().to_string())
        .filter(|mime| mime.starts_with("image/"))
        .unwrap_or_else(|| infer_image_mime_from_url(artwork_url));

    let data = response
        .bytes()
        .map_err(|e| format!("Lecture pochette impossible: {e}"))?
        .to_vec();
    if data.is_empty() {
        return Err("Pochette vide.".to_string());
    }

    Ok(Picture {
        mime_type,
        picture_type: PictureType::CoverFront,
        description: "Cover".to_string(),
        data,
    })
}

fn apply_soundcloud_mp3_tags(
    client: &reqwest::blocking::Client,
    file_path: &Path,
    playlist_name: &str,
    track_index: usize,
    total_tracks: usize,
    track: &SoundcloudDownloadTrack,
) -> Result<(), String> {
    let mut tag = Tag::read_from_path(file_path).unwrap_or_else(|_| Tag::new());

    tag.set_title(&track.title);
    tag.set_artist(&track.artist);

    let album = track
        .album
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(playlist_name);
    tag.set_album(album);

    if let Some(album_artist) = track
        .album_artist
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        tag.set_album_artist(album_artist);
    }

    let track_number = track
        .track_number
        .filter(|value| *value > 0)
        .unwrap_or(track_index as u32);
    if track_number > 0 {
        tag.set_track(track_number);
    }

    let total_tracks = track
        .total_tracks
        .filter(|value| *value > 0)
        .unwrap_or(total_tracks as u32);
    if total_tracks > 0 {
        tag.set_total_tracks(total_tracks);
    }

    if let Some(disc_number) = track.disc_number.filter(|value| *value > 0) {
        tag.set_disc(disc_number);
    }

    if let Some(genre) = track
        .genre
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        tag.set_genre(genre);
    }

    if let Some(year) = track.year {
        tag.set_year(year);
    }

    if let Some(label) = track
        .label
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        tag.set_text("TPUB", label.to_string());
    }

    if let Some(isrc) = track
        .isrc
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        tag.set_text("TSRC", isrc.to_string());
    }

    if let Some(permalink) = track
        .permalink_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        tag.add_frame(Comment {
            lang: "eng".to_string(),
            description: "SOURCE_URL".to_string(),
            text: permalink.to_string(),
        });
    }

    if let Some(artwork_url) = track
        .artwork_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if let Ok(picture) = fetch_cover_picture(client, artwork_url) {
            tag.add_frame(picture);
        }
    }

    tag.write_to_path(file_path, Version::Id3v24)
        .map_err(|e| format!("Ecriture des tags ID3 impossible: {e}"))?;

    Ok(())
}

pub fn build_download_preview(playlist: &FuviPlaylist, paths: &AppPaths) -> Value {
    let name = resolve_playlist_name(&playlist.title);
    let folder = paths.downloads_dir.join(sanitize_path_segment(&name));
    let local_files = count_local_files(&folder);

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

fn download_track_ids(
    fuvi: &FuviService,
    folder: &Path,
    track_ids: &[i64],
    log: &dyn Fn(&str),
) -> (usize, usize, usize) {
    let mut downloaded = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    let total = track_ids.len();

    for (i, track_id) in track_ids.iter().enumerate() {
        if *track_id <= 0 {
            failed += 1;
            log(&format!("[{}/{}] erreur: id track invalide", i + 1, total));
            continue;
        }

        match fuvi.get_download_url(*track_id, "mp3") {
            Ok(info) => {
                let url = info.get("url").map(value_to_string).unwrap_or_default();
                let raw_filename = info
                    .get("filename")
                    .map(value_to_string)
                    .filter(|v| !v.trim().is_empty())
                    .unwrap_or_else(|| format!("{track_id}.mp3"));
                let filename = sanitize_filename(&raw_filename);
                let filepath = folder.join(filename.clone());

                if filepath.exists() {
                    skipped += 1;
                    log(&format!("[{}/{}] deja present: {}", i + 1, total, filename));
                    continue;
                }

                if url.trim().is_empty() {
                    failed += 1;
                    log(&format!(
                        "[{}/{}] erreur: URL de telechargement manquante",
                        i + 1,
                        total
                    ));
                    continue;
                }

                match download_to_file(&fuvi.client, &url, &filepath) {
                    Ok(()) => {
                        downloaded += 1;
                        log(&format!("[{}/{}] telecharge: {}", i + 1, total, filename));
                    }
                    Err(err) => {
                        failed += 1;
                        log(&format!("[{}/{}] erreur: {}", i + 1, total, err));
                    }
                }
            }
            Err(err) => {
                failed += 1;
                log(&format!("[{}/{}] erreur: {}", i + 1, total, err));
            }
        }

        thread::sleep(Duration::from_millis(200));
    }

    (downloaded, skipped, failed)
}

pub fn download_playlist_tracks(
    fuvi: &FuviService,
    playlist: &FuviPlaylist,
    paths: &AppPaths,
    log: &dyn Fn(&str),
) -> Result<Value, String> {
    let name = resolve_playlist_name(&playlist.title);
    let downloads = playlist
        .raw
        .get("downloads")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|track| track.get("id").map(value_to_i64).unwrap_or(0))
        .collect::<Vec<_>>();

    let folder = paths.downloads_dir.join(sanitize_path_segment(&name));
    fs::create_dir_all(&folder)
        .map_err(|e| format!("Impossible de creer le dossier de telechargement: {e}"))?;

    log(&format!(
        "Telechargement dans: {}",
        to_rel_path(&folder, &paths.base_dir)
    ));

    let total = downloads.len();
    let (downloaded, skipped, failed) = download_track_ids(fuvi, &folder, &downloads, log);

    Ok(json!({
        "playlist": name,
        "folder": to_rel_path(&folder, &paths.base_dir),
        "total": total,
        "downloaded": downloaded,
        "skipped": skipped,
        "failed": failed,
    }))
}

pub fn job_fuvi_download(
    payload: &Value,
    paths: &AppPaths,
    log: &dyn Fn(&str),
) -> Result<Value, String> {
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

fn apply_deezer_arl_mp3_tags(
    client: &reqwest::blocking::Client,
    file_path: &Path,
    playlist_name: &str,
    total_tracks: usize,
    track: &DeezerArlTrack,
) -> Result<(), String> {
    let mut tag = Tag::read_from_path(file_path).unwrap_or_else(|_| Tag::new());

    tag.set_title(&track.title);
    tag.set_artist(&track.artist);

    let album = track
        .album
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(playlist_name);
    tag.set_album(album);

    if let Some(n) = track.track_number {
        tag.set_track(n);
    }
    tag.set_total_tracks(total_tracks as u32);

    if let Some(d) = track.disc_number {
        tag.set_disc(d);
    }
    if let Some(genre) = track.genre.as_deref().filter(|s| !s.is_empty()) {
        tag.set_genre(genre);
    }
    if let Some(year) = track.year {
        tag.set_year(year);
    }

    if let Some(cover_url) = track.cover_url.as_deref().filter(|s| !s.is_empty()) {
        if let Ok(picture) = fetch_cover_picture(client, cover_url) {
            tag.add_frame(picture);
        }
    }

    tag.write_to_path(file_path, Version::Id3v24)
        .map_err(|e| format!("Ecriture des tags ID3 impossible: {e}"))
}

pub fn job_deezer_download(
    payload: &Value,
    paths: &AppPaths,
    log: &dyn Fn(&str),
) -> Result<Value, String> {
    let playlist_id = payload_str(payload, "playlist_id");
    let dry_run = payload_bool(payload, "dry_run", false);

    if playlist_id.is_empty() {
        return Err("playlist_id requis".to_string());
    }

    let arl = load_arl(paths)
        .ok_or_else(|| "ARL Deezer non configure. Ajoute ton ARL dans les reglages.".to_string())?;
    job_deezer_arl_download(&arl, &playlist_id, dry_run, paths, log)
}

fn job_deezer_arl_download(
    arl: &str,
    playlist_id: &str,
    dry_run: bool,
    paths: &AppPaths,
    log: &dyn Fn(&str),
) -> Result<Value, String> {
    let client = DeezerArlClient::open(arl)?;
    log(&format!(
        "Session Deezer ARL ouverte ({}{})",
        client.user_name,
        if client.is_free_account { " – Free" } else { " – Premium" }
    ));

    let playlists = client.get_playlists()?;
    let source = playlists
        .iter()
        .find(|p| p.id == playlist_id)
        .ok_or_else(|| format!("Playlist Deezer introuvable: {playlist_id}"))?
        .clone();
    log(&format!("Playlist: {} ({} titres)", source.title, source.tracks));

    let tracks = client.get_tracks(playlist_id)?;
    if tracks.is_empty() {
        return Err("Aucun titre recupere depuis la playlist Deezer.".to_string());
    }

    let downloadable = tracks.iter().filter(|t| !t.md5_origin.is_empty()).count();
    let missing_meta = tracks.len().saturating_sub(downloadable);
    let playlist_name = resolve_playlist_name(&source.title);
    let folder = paths.downloads_dir.join(sanitize_path_segment(&playlist_name));
    let local_files = count_local_files(&folder);
    let pending_estimate = downloadable.saturating_sub(local_files);

    let mut preview = json!({
        "source": "deezer_arl",
        "playlist": playlist_name,
        "folder": to_rel_path(&folder, &paths.base_dir),
        "source_tracks": tracks.len(),
        "downloadable_tracks": downloadable,
        "missing_metadata": missing_meta,
        "local_files": local_files,
        "pending_estimate": pending_estimate,
    });

    log(&format!(
        "Pre-etat: {} titres, {} telechargeables, {} sans metadata.",
        tracks.len(),
        downloadable,
        missing_meta
    ));

    if dry_run {
        if let Some(map) = preview.as_object_mut() {
            map.insert("preview_only".to_string(), Value::Bool(true));
        }
        return Ok(preview);
    }

    fs::create_dir_all(&folder)
        .map_err(|e| format!("Impossible de creer le dossier de telechargement: {e}"))?;
    log(&format!(
        "Telechargement dans: {}",
        to_rel_path(&folder, &paths.base_dir)
    ));

    let mut downloaded = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    let mut tagged = 0usize;
    let mut tag_errors = 0usize;
    let total = tracks.len();

    for (i, track) in tracks.iter().enumerate() {
        let label = match (track.artist.trim(), track.title.trim()) {
            ("", "") => track.id.clone(),
            ("", t) => t.to_string(),
            (a, "") => format!("{a} - {}", track.id),
            (a, t) => format!("{a} - {t}"),
        };
        let filename = sanitize_filename(&format!("{label}.mp3"));
        let filepath = folder.join(&filename);

        if filepath.exists() {
            skipped += 1;
            log(&format!("[{}/{}] deja present: {}", i + 1, total, filename));
            continue;
        }

        if track.md5_origin.is_empty() {
            failed += 1;
            log(&format!(
                "[{}/{}] erreur: metadata manquante ({})",
                i + 1,
                total,
                label
            ));
            continue;
        }

        match client.download_track(track, &filepath) {
            Ok(()) => {
                downloaded += 1;
                log(&format!("[{}/{}] telecharge: {}", i + 1, total, filename));

                match apply_deezer_arl_mp3_tags(
                    client.http_client(),
                    &filepath,
                    &source.title,
                    total,
                    track,
                ) {
                    Ok(()) => {
                        tagged += 1;
                    }
                    Err(err) => {
                        tag_errors += 1;
                        log(&format!(
                            "[{}/{}] avertissement tags: {}",
                            i + 1,
                            total,
                            err
                        ));
                    }
                }
            }
            Err(err) => {
                failed += 1;
                log(&format!("[{}/{}] erreur: {}", i + 1, total, err));
            }
        }

        thread::sleep(Duration::from_millis(300));
    }

    Ok(json!({
        "source": "deezer_arl",
        "playlist": source.title,
        "folder": to_rel_path(&folder, &paths.base_dir),
        "source_tracks": total,
        "downloadable_tracks": downloadable,
        "missing_metadata": missing_meta,
        "total": total,
        "downloaded": downloaded,
        "skipped": skipped,
        "failed": failed,
        "tagged": tagged,
        "tag_errors": tag_errors,
        "preview_only": false,
    }))
}

pub fn job_soundcloud_download(
    payload: &Value,
    paths: &AppPaths,
    log: &dyn Fn(&str),
) -> Result<Value, String> {
    let playlist_id = payload_str(payload, "playlist_id");
    let dry_run = payload_bool(payload, "dry_run", false);

    if playlist_id.is_empty() {
        return Err("playlist_id requis".to_string());
    }

    let soundcloud = SoundcloudService::open(paths)?;
    log("Session SoundCloud ouverte");

    let soundcloud_playlists = soundcloud.get_playlists()?;
    let source = soundcloud_playlists
        .iter()
        .find(|playlist| playlist.id == playlist_id)
        .ok_or_else(|| format!("Playlist SoundCloud introuvable: {playlist_id}"))?;
    log(&format!(
        "Lecture de la playlist SoundCloud: {}",
        source.title
    ));

    let tracks = soundcloud.get_download_tracks(&source.id)?;
    if tracks.is_empty() {
        return Err("Aucun titre recupere depuis la playlist SoundCloud.".to_string());
    }

    let playlist_name = resolve_playlist_name(&source.title);
    let folder = paths
        .downloads_dir
        .join(sanitize_path_segment(&playlist_name));
    let local_files = count_local_files(&folder);
    let downloadable = tracks
        .iter()
        .filter(|track| track.download_url.is_some())
        .count();
    let unavailable = tracks.len().saturating_sub(downloadable);
    let pending_estimate = downloadable.saturating_sub(local_files);

    let mut preview = json!({
        "source": "soundcloud",
        "playlist": playlist_name,
        "folder": to_rel_path(&folder, &paths.base_dir),
        "source_tracks": tracks.len(),
        "downloadable_tracks": downloadable,
        "unavailable_tracks": unavailable,
        "local_files": local_files,
        "pending_estimate": pending_estimate,
    });

    log(&format!(
        "Pre-etat SoundCloud: {} titres source, {} telechargeables, {} indisponibles.",
        tracks.len(),
        downloadable,
        unavailable
    ));

    if dry_run {
        if let Some(map) = preview.as_object_mut() {
            map.insert("preview_only".to_string(), Value::Bool(true));
        }
        return Ok(preview);
    }

    fs::create_dir_all(&folder)
        .map_err(|e| format!("Impossible de creer le dossier de telechargement: {e}"))?;
    log(&format!(
        "Telechargement dans: {}",
        to_rel_path(&folder, &paths.base_dir)
    ));

    let mut downloaded = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    let mut tagged = 0usize;
    let mut tag_errors = 0usize;
    let mut tag_skipped_format = 0usize;
    let total = tracks.len();

    for (i, track) in tracks.into_iter().enumerate() {
        let label = match (track.artist.trim(), track.title.trim()) {
            ("", "") => track.id.to_string(),
            ("", title) => title.to_string(),
            (artist, "") => format!("{artist} - {}", track.id),
            (artist, title) => format!("{artist} - {title}"),
        };
        let extension = track.extension.trim().to_lowercase();
        let extension = if extension.is_empty() {
            "mp3".to_string()
        } else {
            extension
        };
        let filename = sanitize_filename(&format!("{label}.{extension}"));
        let filepath = folder.join(filename.clone());

        if filepath.exists() {
            skipped += 1;
            log(&format!("[{}/{}] deja present: {}", i + 1, total, filename));
            continue;
        }

        let Some(url) = track.download_url.as_deref() else {
            failed += 1;
            let reason = track
                .error
                .unwrap_or_else(|| "URL SoundCloud indisponible".to_string());
            log(&format!(
                "[{}/{}] erreur: {} ({})",
                i + 1,
                total,
                reason,
                label
            ));
            continue;
        };

        match download_to_file(soundcloud.http_client(), url, &filepath) {
            Ok(()) => {
                downloaded += 1;
                log(&format!("[{}/{}] telecharge: {}", i + 1, total, filename));

                if extension == "mp3" {
                    match apply_soundcloud_mp3_tags(
                        soundcloud.http_client(),
                        &filepath,
                        &source.title,
                        i + 1,
                        total,
                        &track,
                    ) {
                        Ok(()) => {
                            tagged += 1;
                        }
                        Err(err) => {
                            tag_errors += 1;
                            log(&format!(
                                "[{}/{}] avertissement tags: {}",
                                i + 1,
                                total,
                                err
                            ));
                        }
                    }
                } else {
                    tag_skipped_format += 1;
                }
            }
            Err(err) => {
                failed += 1;
                log(&format!("[{}/{}] erreur: {}", i + 1, total, err));
            }
        }

        thread::sleep(Duration::from_millis(200));
    }

    Ok(json!({
        "source": "soundcloud",
        "playlist": source.title,
        "folder": to_rel_path(&folder, &paths.base_dir),
        "source_tracks": total,
        "downloadable_tracks": downloadable,
        "unavailable_tracks": unavailable,
        "total": total,
        "downloaded": downloaded,
        "skipped": skipped,
        "failed": failed,
        "tagged": tagged,
        "tag_errors": tag_errors,
        "tag_skipped_format": tag_skipped_format,
        "preview_only": false,
    }))
}
