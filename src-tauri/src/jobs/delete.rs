use serde_json::{json, Value};

use crate::config::AppPaths;
use crate::services::deezer::DeezerService;
use crate::utils::{payload_bool, value_to_string};

pub fn job_deezer_delete(
    payload: &Value,
    paths: &AppPaths,
    log: &dyn Fn(&str),
) -> Result<Value, String> {
    let dry_run = payload_bool(payload, "dry_run", true);
    let raw_ids = payload
        .get("playlist_ids")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let playlist_ids: Vec<String> = raw_ids
        .into_iter()
        .map(|item| value_to_string(&item).trim().to_string())
        .filter(|v| !v.is_empty())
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
        log(&format!(
            "Suppression prevue: {} ({})",
            target.title, target.id
        ));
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
