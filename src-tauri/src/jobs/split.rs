use serde_json::Value;

use crate::config::AppPaths;
use crate::services::deezer::DeezerService;
use crate::utils::payload_str;

pub fn job_deezer_split(
    payload: &Value,
    paths: &AppPaths,
    log: &dyn Fn(&str),
) -> Result<Value, String> {
    let playlist_id = payload_str(payload, "playlist_id");
    let mode = payload_str(payload, "mode").to_lowercase();
    let by_decade = mode == "decade";
    let dry_run = crate::utils::payload_bool(payload, "dry_run", true);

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
        let v = payload_str(payload, "prefix");
        if v.trim().is_empty() {
            source_title.clone()
        } else {
            v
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
        let state = if target.exists {
            "existante"
        } else {
            "a creer"
        };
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
