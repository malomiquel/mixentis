use serde_json::{json, Value};

use crate::config::AppPaths;
use crate::jobs::download::{build_download_preview, download_playlist_tracks};
use crate::services::deezer::DeezerService;
use crate::services::fuvi::{FuviPlaylist, FuviService};
use crate::utils::{payload_bool, payload_str, value_to_i64, value_to_string};

pub fn transfer_deezer_to_fuvi(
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

pub fn job_fuvi_build(
    payload: &Value,
    paths: &AppPaths,
    log: &dyn Fn(&str),
) -> Result<Value, String> {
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
            let already_present = map.get("already_present").map(value_to_i64).unwrap_or(0);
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
        let target_id = result
            .get("playlist_id")
            .map(value_to_string)
            .unwrap_or_default();
        let target = FuviService::find_playlist(&playlists, &target_id)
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
