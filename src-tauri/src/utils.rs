use reqwest::header::HeaderValue;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn value_to_i64(value: &Value) -> i64 {
    match value {
        Value::Number(n) => n.as_i64().unwrap_or(0),
        Value::String(s) => s.parse::<i64>().unwrap_or(0),
        Value::Bool(true) => 1,
        _ => 0,
    }
}

pub fn value_to_string(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        _ => compact_json(value),
    }
}

pub fn compact_json(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "<json>".to_string())
}

pub fn json_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                return i != 0;
            }
            if let Some(u) = n.as_u64() {
                return u != 0;
            }
            n.as_f64().is_some_and(|f| f != 0.0)
        }
        Value::String(s) => !s.is_empty(),
        Value::Array(v) => !v.is_empty(),
        Value::Object(m) => !m.is_empty(),
    }
}

pub fn payload_str(payload: &Value, key: &str) -> String {
    payload
        .get(key)
        .map(value_to_string)
        .unwrap_or_default()
        .trim()
        .to_string()
}

pub fn payload_bool(payload: &Value, key: &str, default: bool) -> bool {
    match payload.get(key) {
        None => default,
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => {
            let n = s.trim().to_lowercase();
            matches!(n.as_str(), "1" | "true" | "yes" | "on" | "oui")
        }
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(_) => default,
    }
}

pub fn extract_year(date_str: &str) -> String {
    if date_str.len() >= 4 {
        let year = &date_str[0..4];
        if year.chars().all(|c| c.is_ascii_digit()) {
            let n = year.parse::<i32>().unwrap_or(0);
            if n >= 1900 {
                return year.to_string();
            }
        }
    }
    "Inconnue".to_string()
}

pub fn to_rel_path(path: &Path, base: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

pub fn sanitize_path_segment(input: &str) -> String {
    let mut output = String::new();
    for ch in input.chars() {
        if ch.is_ascii_control()
            || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        {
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

pub fn sanitize_filename(input: &str) -> String {
    let name = sanitize_path_segment(input);
    if name.is_empty() {
        "track.mp3".to_string()
    } else {
        name
    }
}

pub fn now_epoch_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn format_time_hms() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let day = now % 86_400;
    let h = day / 3_600;
    let m = (day % 3_600) / 60;
    let s = day % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

pub fn header_value(value: &str) -> Result<HeaderValue, String> {
    HeaderValue::from_str(value).map_err(|e| format!("Header invalide: {e}"))
}

pub fn map_reqwest_error(err: &reqwest::Error) -> String {
    let msg = err.to_string();
    let lower = msg.to_lowercase();

    if lower.contains("dns")
        || lower.contains("name or service not known")
        || lower.contains("failed to lookup address information")
        || lower.contains("temporary failure in name resolution")
        || lower.contains("nodename nor servname provided")
    {
        return "Resolution DNS impossible vers le service externe.".to_string();
    }

    if err.is_timeout() {
        return "Timeout reseau vers un service externe. Reessaie dans quelques secondes."
            .to_string();
    }
    if err.is_connect()
        || lower.contains("connection aborted")
        || lower.contains("remotedisconnected")
        || lower.contains("connection reset")
        || lower.contains("connection refused")
    {
        return "Connexion interrompue vers un service externe. Reessaie dans quelques secondes."
            .to_string();
    }

    msg
}

pub fn api_error_message(message: &str) -> String {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return "Erreur inconnue".to_string();
    }
    let lower = trimmed.to_lowercase();
    if lower.contains("timeout") {
        return "Timeout reseau vers un service externe. Reessaie dans quelques secondes."
            .to_string();
    }
    if lower.contains("connection") && lower.contains("interromp") {
        return "Connexion interrompue vers un service externe. Reessaie dans quelques secondes."
            .to_string();
    }
    trimmed.to_string()
}

pub fn resolve_downloads_dir(path_arg: &str, default_downloads_dir: &Path) -> PathBuf {
    if path_arg.trim().is_empty() {
        default_downloads_dir.to_path_buf()
    } else {
        PathBuf::from(path_arg.trim())
    }
}
