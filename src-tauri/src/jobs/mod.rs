pub mod build;
pub mod delete;
pub mod download;
pub mod split;

use serde_json::Value;

use crate::config::AppPaths;

pub fn run_job_action(
    action: &str,
    payload: &Value,
    paths: &AppPaths,
    log: &dyn Fn(&str),
) -> Result<Value, String> {
    match action {
        "deezer_split" => split::job_deezer_split(payload, paths, log),
        "deezer_delete" => delete::job_deezer_delete(payload, paths, log),
        "deezer_download" => download::job_deezer_download(payload, paths, log),
        "fuvi_build" => build::job_fuvi_build(payload, paths, log),
        "fuvi_download" => download::job_fuvi_download(payload, paths, log),
        "soundcloud_download" => download::job_soundcloud_download(payload, paths, log),
        _ => Err(format!("Action de job inconnue: {action}")),
    }
}
