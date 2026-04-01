use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::cookie::Jar;
use reqwest::header::HeaderMap;

use crate::cookies::REQUEST_TIMEOUT_SECONDS;
use crate::utils::map_reqwest_error;

pub fn build_http_client(headers: HeaderMap, jar: Arc<Jar>) -> Result<Client, String> {
    Client::builder()
        .default_headers(headers)
        .cookie_provider(jar)
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECONDS))
        .build()
        .map_err(|e| format!("Impossible d'initialiser le client HTTP: {e}"))
}

pub fn download_to_file(client: &Client, url: &str, file_path: &Path) -> Result<(), String> {
    let response = client.get(url).send().map_err(|e| map_reqwest_error(&e))?;

    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }

    let mut reader = response;
    let mut out = std::fs::File::create(file_path)
        .map_err(|e| format!("Impossible de creer {}: {e}", file_path.display()))?;
    let mut buffer = [0_u8; 8192];

    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|e| format!("Erreur de lecture HTTP: {e}"))?;
        if read == 0 {
            break;
        }
        out.write_all(&buffer[..read])
            .map_err(|e| format!("Erreur d'ecriture fichier: {e}"))?;
    }

    Ok(())
}
