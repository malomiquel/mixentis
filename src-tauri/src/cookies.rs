use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use reqwest::cookie::Jar;
use reqwest::header::HeaderMap;
use reqwest::Url;
use serde_json::{Map, Value};

use crate::config::AppPaths;
use crate::http::build_http_client;
use crate::models::CookieStatus;
use crate::utils::value_to_string;

pub const REQUEST_TIMEOUT_SECONDS: u64 = 20;
pub const REQUEST_RETRIES: usize = 3;
pub const REQUEST_RETRY_BACKOFF_SECONDS: f64 = 0.7;

#[derive(Clone, Copy)]
pub enum Provider {
    Fuvi,
    Soundcloud,
}

impl Provider {
    pub fn from_str(raw: &str) -> Result<Self, String> {
        match raw.trim().to_lowercase().as_str() {
            "fuvi" => Ok(Self::Fuvi),
            "soundcloud" => Ok(Self::Soundcloud),
            _ => Err(format!("Provider cookies inconnu: {raw}")),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Fuvi => "fuvi",
            Self::Soundcloud => "soundcloud",
        }
    }

    pub fn default_domain(&self) -> &'static str {
        match self {
            Self::Fuvi => "music.fuvi-clan.com",
            Self::Soundcloud => ".soundcloud.com",
        }
    }

    pub fn file_path<'a>(&self, paths: &'a AppPaths) -> &'a Path {
        match self {
            Self::Fuvi => &paths.fuvi_cookies_file,
            Self::Soundcloud => &paths.soundcloud_cookies_file,
        }
    }
}

#[derive(Clone)]
pub struct CookieEntry {
    pub name: String,
    pub value: String,
    pub domain: String,
}

pub fn read_cookie_entries(path: &Path, default_domain: &str) -> Result<Vec<CookieEntry>, String> {
    let raw = fs::read_to_string(path).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            format!("Fichier {} introuvable.", path.display())
        } else {
            format!("Impossible de lire {}: {e}", path.display())
        }
    })?;

    let payload: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("JSON invalide dans {}: {e}", path.display()))?;
    let normalized = normalize_cookies_payload(payload, default_domain)?;

    let mut out = Vec::new();
    for item in normalized {
        if let Some(map) = item.as_object() {
            let name = map.get("name").map(value_to_string).unwrap_or_default();
            let value = map.get("value").map(value_to_string).unwrap_or_default();
            let domain = map
                .get("domain")
                .map(value_to_string)
                .filter(|d| !d.trim().is_empty())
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

pub fn normalize_cookies_payload(
    payload: Value,
    default_domain: &str,
) -> Result<Vec<Value>, String> {
    let normalized = if payload.is_object() {
        payload.get("cookies").cloned().ok_or_else(|| {
            "Format JSON invalide: tableau attendu ou objet {\"cookies\":[...]}.".to_string()
        })?
    } else {
        payload
    };

    let array = normalized.as_array().cloned().ok_or_else(|| {
        "Format JSON invalide: tableau attendu ou objet {\"cookies\":[...]}.".to_string()
    })?;

    if array.is_empty() {
        return Err("Le fichier JSON ne contient aucun cookie.".to_string());
    }

    let mut out: Vec<Value> = Vec::new();
    for (i, item) in array.into_iter().enumerate() {
        let mut obj: Map<String, Value> = item
            .as_object()
            .cloned()
            .ok_or_else(|| format!("Cookie #{}: objet attendu.", i + 1))?;

        let name = obj
            .get("name")
            .map(value_to_string)
            .unwrap_or_default()
            .trim()
            .to_string();
        if name.is_empty() {
            return Err(format!("Cookie #{}: champ 'name' manquant.", i + 1));
        }

        if !obj.contains_key("value") || obj.get("value").is_some_and(Value::is_null) {
            return Err(format!("Cookie #{}: champ 'value' manquant.", i + 1));
        }

        let value = obj.get("value").map(value_to_string).unwrap_or_default();
        let domain = obj
            .get("domain")
            .map(value_to_string)
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| default_domain.to_string());

        obj.insert("name".to_string(), Value::String(name));
        obj.insert("value".to_string(), Value::String(value));
        obj.insert("domain".to_string(), Value::String(domain));

        out.push(Value::Object(obj));
    }

    Ok(out)
}

pub fn load_jar(cookie_file: &Path, default_domain: &str) -> Result<Arc<Jar>, String> {
    let cookies = read_cookie_entries(cookie_file, default_domain)?;
    let jar = Arc::new(Jar::default());

    for cookie in cookies {
        let domain = if cookie.domain.trim().is_empty() {
            default_domain.to_string()
        } else {
            cookie.domain.clone()
        };
        let host = domain.trim_start_matches('.');
        let url = Url::parse(&format!("https://{host}/"))
            .unwrap_or_else(|_| Url::parse("https://example.com/").expect("static URL"));
        let cookie_str = format!(
            "{}={}; Domain={}; Path=/",
            cookie.name, cookie.value, domain
        );
        jar.add_cookie_str(&cookie_str, &url);
    }

    Ok(jar)
}

pub fn client_and_jar_with_cookies(
    cookie_file: &Path,
    default_domain: &str,
    headers: HeaderMap,
) -> Result<(reqwest::blocking::Client, Arc<Jar>), String> {
    let jar = load_jar(cookie_file, default_domain)?;
    let client = build_http_client(headers, Arc::clone(&jar))?;
    Ok((client, jar))
}

pub fn cookie_status(provider: Provider, paths: &AppPaths) -> CookieStatus {
    let path = provider.file_path(paths);
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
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

    if let Ok(meta) = fs::metadata(path) {
        status.size_bytes = meta.len();
        status.updated_at = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs_f64());
    }

    let parsed = read_cookie_entries(path, provider.default_domain());
    let cookies = match parsed {
        Ok(v) => v,
        Err(e) => {
            status.error = Some(e);
            return status;
        }
    };

    status.valid_json = true;
    status.cookie_count = cookies.len();

    let auth_result = match provider {
        Provider::Fuvi => {
            use crate::services::fuvi::FuviService;
            match FuviService::open(paths) {
                Ok(svc) => svc.ensure_session_valid().map(|_| ()),
                Err(e) => {
                    status.auth_valid = Some(false);
                    status.auth_error = Some(e);
                    status.ready = false;
                    return status;
                }
            }
        }
        Provider::Soundcloud => {
            use crate::services::soundcloud::SoundcloudService;
            match SoundcloudService::open(paths) {
                Ok(svc) => svc.ensure_session_valid().map(|_| ()),
                Err(e) => {
                    status.auth_valid = Some(false);
                    status.auth_error = Some(e);
                    status.ready = false;
                    return status;
                }
            }
        }
    };

    match auth_result {
        Ok(()) => {
            status.auth_valid = Some(true);
        }
        Err(e) => {
            status.auth_valid = Some(false);
            status.auth_error = Some(e);
        }
    }

    status.ready = status.valid_json && status.auth_valid == Some(true);
    status
}

pub fn all_cookies_status(paths: &AppPaths) -> HashMap<String, CookieStatus> {
    let fuvi = cookie_status(Provider::Fuvi, paths);
    let soundcloud = cookie_status(Provider::Soundcloud, paths);
    HashMap::from([
        ("fuvi".to_string(), fuvi),
        ("soundcloud".to_string(), soundcloud),
    ])
}
