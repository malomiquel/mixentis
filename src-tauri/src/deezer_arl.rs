use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use aes::Aes128;
use blowfish::Blowfish;
use byteorder::BigEndian;
use cipher::{Block, BlockDecrypt, BlockEncrypt, KeyInit};
use reqwest::cookie::Jar;
use reqwest::Url;
use serde_json::{json, Value};

use crate::config::AppPaths;
use crate::cookies::{REQUEST_RETRIES, REQUEST_RETRY_BACKOFF_SECONDS};
use crate::utils::{map_reqwest_error, value_to_i64, value_to_string};

const AES_KEY: &[u8; 16] = b"jo6aey6haid2Teih";
const BF_SECRET: &[u8; 16] = b"g4el58wc0zvf9na1";
const GW_URL: &str = "https://www.deezer.com/ajax/gw-light.php";
const MEDIA_URL_API: &str = "https://media.deezer.com/v1/get_url";

// ─── Data types ─────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct DeezerArlPlaylist {
    pub id: String,
    pub title: String,
    pub tracks: usize,
}

#[derive(Clone)]
pub struct DeezerArlTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub cover_url: Option<String>,
    pub md5_origin: String,
    pub media_version: String,
    pub filesize_320: u64,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub track_token: Option<String>,
}

// ─── ARL Client ──────────────────────────────────────────────────────────────

pub struct DeezerArlClient {
    pub client: reqwest::blocking::Client,
    check_form: String,
    license_token: Option<String>,
    pub user_id: i64,
    pub user_name: String,
    pub is_free_account: bool,
}

impl DeezerArlClient {
    pub fn open(arl: &str) -> Result<Self, String> {
        let arl = arl.trim();
        if arl.is_empty() {
            return Err("ARL vide.".to_string());
        }

        let jar = Arc::new(Jar::default());
        let deezer_url: Url = "https://www.deezer.com/".parse().expect("static URL");
        jar.add_cookie_str(
            &format!("arl={}; Domain=.deezer.com; Path=/", arl),
            &deezer_url,
        );

        let client = reqwest::blocking::ClientBuilder::new()
            .cookie_provider(Arc::clone(&jar))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| format!("Erreur creation client HTTP: {e}"))?;

        let resp = client
            .post(GW_URL)
            .query(&[
                ("method", "deezer.getUserData"),
                ("api_version", "1.0"),
                ("api_token", "null"),
                ("input", "3"),
            ])
            .json(&json!({}))
            .send()
            .map_err(|e| {
                format!(
                    "Impossible de contacter Deezer: {}",
                    map_reqwest_error(&e)
                )
            })?;

        if !resp.status().is_success() {
            return Err(format!(
                "Erreur Deezer getUserData (HTTP {}).",
                resp.status().as_u16()
            ));
        }

        let body: Value = resp
            .json()
            .map_err(|e| format!("Reponse JSON invalide: {e}"))?;

        let check_form = body
            .pointer("/results/checkForm")
            .map(value_to_string)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "checkForm manquant – ARL invalide ou expire.".to_string())?;

        let user_id = body
            .pointer("/results/USER/USER_ID")
            .map(value_to_i64)
            .unwrap_or(0);

        if user_id == 0 {
            return Err("ARL invalide ou expire: USER_ID = 0.".to_string());
        }

        let user_name = body
            .pointer("/results/USER/BLOG_NAME")
            .map(value_to_string)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Utilisateur Deezer".to_string());
        let license_token = body
            .pointer("/results/USER/OPTIONS/license_token")
            .map(value_to_string)
            .filter(|s| !s.is_empty());

        let offer_name = body
            .pointer("/results/OFFER_NAME")
            .map(value_to_string)
            .unwrap_or_default()
            .to_lowercase();
        let is_free_account = offer_name.contains("free") || offer_name.is_empty();

        Ok(DeezerArlClient {
            client,
            check_form,
            license_token,
            user_id,
            user_name,
            is_free_account,
        })
    }

    fn api(&self, method: &str, params: Value) -> Result<Value, String> {
        let resp = self
            .client
            .post(GW_URL)
            .query(&[
                ("method", method),
                ("api_version", "1.0"),
                ("api_token", self.check_form.as_str()),
                ("input", "3"),
            ])
            .json(&params)
            .send()
            .map_err(|e| {
                format!(
                    "Erreur API Deezer {method}: {}",
                    map_reqwest_error(&e)
                )
            })?;

        if !resp.status().is_success() {
            return Err(format!(
                "Erreur API Deezer {method} (HTTP {}).",
                resp.status().as_u16()
            ));
        }

        let body: Value = resp
            .json()
            .map_err(|e| format!("Reponse JSON invalide ({method}): {e}"))?;

        if let Some(err) = body.get("error") {
            if let Some(arr) = err.as_array() {
                if !arr.is_empty() {
                    return Err(format!(
                        "Erreur API Deezer {method}: {}",
                        serde_json::to_string(err).unwrap_or_default()
                    ));
                }
            } else if err.is_object() {
                let obj = err.as_object().unwrap();
                if !obj.is_empty() {
                    return Err(format!(
                        "Erreur API Deezer {method}: {}",
                        serde_json::to_string(err).unwrap_or_default()
                    ));
                }
            }
        }

        Ok(body.get("results").cloned().unwrap_or(body))
    }

    pub fn http_client(&self) -> &reqwest::blocking::Client {
        &self.client
    }

    pub fn get_playlists(&self) -> Result<Vec<DeezerArlPlaylist>, String> {
        let result = self.api(
            "deezer.pageProfile",
            json!({
                "nb": 200,
                "tab": "playlists",
                "user_id": self.user_id,
            }),
        )?;

        let data = result
            .pointer("/TAB/playlists/data")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut playlists = Vec::new();
        for item in data {
            let id = item
                .get("PLAYLIST_ID")
                .map(value_to_string)
                .unwrap_or_default();
            if id.is_empty() {
                continue;
            }
            playlists.push(DeezerArlPlaylist {
                id,
                title: item
                    .get("TITLE")
                    .map(value_to_string)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "Sans titre".to_string()),
                tracks: item.get("NB_SONG").map(value_to_i64).unwrap_or(0).max(0) as usize,
            });
        }

        playlists.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        Ok(playlists)
    }

    pub fn get_tracks(&self, playlist_id: &str) -> Result<Vec<DeezerArlTrack>, String> {
        let mut tracks = Vec::new();
        let mut offset = 0usize;
        let limit = 50usize;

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
                    "header": true,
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

            let count = song_data.len();
            for song in song_data {
                if let Some(track) = parse_track(&song) {
                    tracks.push(track);
                }
            }

            offset += count;
            if offset >= total {
                break;
            }

            thread::sleep(Duration::from_millis(200));
        }

        Ok(tracks)
    }

    pub fn download_track(&self, track: &DeezerArlTrack, dest: &Path) -> Result<(), String> {
        if track.md5_origin.is_empty() || track.media_version.is_empty() {
            return Err(format!(
                "Metadata manquante pour: {}",
                track.title
            ));
        }

        let qualities: Vec<&str> = if !self.is_free_account && track.filesize_320 > 0 {
            vec!["MP3_320", "MP3_128"]
        } else {
            vec!["MP3_128"]
        };

        let mut urls: Vec<String> = Vec::new();
        let mut seen_urls = HashSet::new();

        if let (Some(track_token), Some(license_token)) =
            (track.track_token.as_deref(), self.license_token.as_deref())
        {
            for quality in &qualities {
                if let Some(url) = self.get_media_url(track_token, license_token, quality) {
                    if seen_urls.insert(url.clone()) {
                        urls.push(url);
                    }
                }
            }
        }

        for quality in &qualities {
            let quality_code = match *quality {
                "MP3_320" => 3u8,
                _ => 1u8,
            };
            let url = build_cdn_url(
                &track.md5_origin,
                quality_code,
                &track.id,
                &track.media_version,
            );
            if seen_urls.insert(url.clone()) {
                urls.push(url);
            }
        }

        if urls.is_empty() {
            return Err(format!(
                "Impossible de generer une URL de telechargement pour '{}'.",
                track.title
            ));
        }

        let mut last_error = String::new();

        for url in urls {
            let host = Url::parse(&url)
                .ok()
                .and_then(|parsed| parsed.host_str().map(str::to_string))
                .unwrap_or_else(|| "hote inconnu".to_string());

            for attempt in 1..=REQUEST_RETRIES {
                let response = match self.client.get(&url).send() {
                    Ok(resp) => resp,
                    Err(err) => {
                        last_error = format!(
                            "Erreur telechargement ({host}): {}",
                            map_reqwest_error(&err)
                        );
                        if attempt < REQUEST_RETRIES {
                            let backoff = REQUEST_RETRY_BACKOFF_SECONDS * attempt as f64;
                            thread::sleep(Duration::from_secs_f64(backoff));
                            continue;
                        }
                        break;
                    }
                };

                if !response.status().is_success() {
                    let code = response.status().as_u16();
                    last_error = format!("HTTP {code} pour '{}' ({host})", track.title);

                    let retryable = code == 429 || response.status().is_server_error();
                    if retryable && attempt < REQUEST_RETRIES {
                        let backoff = REQUEST_RETRY_BACKOFF_SECONDS * attempt as f64;
                        thread::sleep(Duration::from_secs_f64(backoff));
                        continue;
                    }
                    break;
                }

                let bytes = match response.bytes() {
                    Ok(payload) => payload,
                    Err(err) => {
                        last_error = format!(
                            "Erreur lecture bytes ({host}): {}",
                            map_reqwest_error(&err)
                        );
                        if attempt < REQUEST_RETRIES {
                            let backoff = REQUEST_RETRY_BACKOFF_SECONDS * attempt as f64;
                            thread::sleep(Duration::from_secs_f64(backoff));
                            continue;
                        }
                        break;
                    }
                };

                if bytes.is_empty() {
                    last_error = format!("Fichier vide pour '{}' ({host})", track.title);
                    if attempt < REQUEST_RETRIES {
                        let backoff = REQUEST_RETRY_BACKOFF_SECONDS * attempt as f64;
                        thread::sleep(Duration::from_secs_f64(backoff));
                        continue;
                    }
                    break;
                }

                let decrypted = decrypt_track(&bytes, &track.id);

                let mut file = fs::File::create(dest)
                    .map_err(|e| format!("Impossible de creer le fichier: {e}"))?;
                file.write_all(&decrypted)
                    .map_err(|e| format!("Impossible d'ecrire le fichier: {e}"))?;

                return Ok(());
            }
        }

        if last_error.is_empty() {
            Err(format!(
                "Aucune URL valide trouvee pour '{}'.",
                track.title
            ))
        } else {
            Err(last_error)
        }
    }

    fn get_media_url(
        &self,
        track_token: &str,
        license_token: &str,
        quality: &str,
    ) -> Option<String> {
        let body = json!({
            "license_token": license_token,
            "media": [{
                "type": "FULL",
                "formats": [{
                    "cipher": "BF_CBC_STRIPE",
                    "format": quality
                }]
            }],
            "track_tokens": [track_token]
        });

        let response = self
            .client
            .post(MEDIA_URL_API)
            .json(&body)
            .send()
            .ok()?;
        if !response.status().is_success() {
            return None;
        }

        let payload: Value = response.json().ok()?;
        let data = payload.get("data")?.as_array()?;
        let first = data.first()?;
        let media = first.get("media")?.as_array()?;
        let media_first = media.first()?;
        let sources = media_first.get("sources")?.as_array()?;

        for source in sources {
            if let Some(url) = source
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                return Some(url.to_string());
            }
        }
        None
    }
}

fn parse_track(song: &Value) -> Option<DeezerArlTrack> {
    let id = song
        .get("SNG_ID")
        .map(value_to_string)
        .filter(|s| !s.is_empty())?;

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
    let album = song
        .get("ALB_TITLE")
        .map(value_to_string)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let md5_origin = song
        .get("MD5_ORIGIN")
        .map(value_to_string)
        .unwrap_or_default();
    let media_version = song
        .get("MEDIA_VERSION")
        .map(value_to_string)
        .unwrap_or_default();

    let filesize_320 = parse_filesize(song.get("FILESIZE_MP3_320"));

    let track_number = parse_u32_field(song.get("TRACK_NUMBER")).filter(|&n| n > 0);
    let disc_number = song
        .get("DISK_NUMBER")
        .or_else(|| song.get("DISC_NUMBER"))
        .and_then(|v| parse_u32_field(Some(v)))
        .filter(|&n| n > 0);

    let year = song
        .get("PHYSICAL_RELEASE_DATE")
        .and_then(Value::as_str)
        .and_then(|s| s.get(..4))
        .and_then(|s| s.parse::<i32>().ok())
        .filter(|&y| y >= 1900);

    let genre = song
        .pointer("/GENRES/data/0/GENRE_NAME")
        .map(value_to_string)
        .filter(|s| !s.is_empty());
    let track_token = song
        .get("TRACK_TOKEN")
        .map(value_to_string)
        .filter(|s| !s.is_empty());

    let cover_url = song
        .get("ALB_PICTURE")
        .map(value_to_string)
        .filter(|s| !s.is_empty())
        .map(|pic| {
            format!(
                "https://e-cdns-images.dzcdn.net/images/cover/{}/1000x1000-000000-80-0-0.jpg",
                pic
            )
        });

    Some(DeezerArlTrack {
        id,
        title,
        artist,
        album,
        cover_url,
        md5_origin,
        media_version,
        filesize_320,
        track_number,
        disc_number,
        year,
        genre,
        track_token,
    })
}

fn parse_filesize(v: Option<&Value>) -> u64 {
    match v {
        Some(Value::String(s)) => s.parse::<u64>().unwrap_or(0),
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        _ => 0,
    }
}

fn parse_u32_field(v: Option<&Value>) -> Option<u32> {
    match v {
        Some(Value::String(s)) => s.trim().parse::<u32>().ok(),
        Some(Value::Number(n)) => n.as_u64().map(|n| n as u32),
        _ => None,
    }
}

// ─── Crypto ──────────────────────────────────────────────────────────────────

fn build_cdn_url(md5_origin: &str, quality: u8, track_id: &str, media_version: &str) -> String {
    let cdn_char = md5_origin.get(..1).unwrap_or("e");
    let encrypted = encrypt_download_url(md5_origin, quality, track_id, media_version);
    format!("https://e-cdns-proxy-{cdn_char}.dzcdn.net/mobile/1/{encrypted}")
}

fn encrypt_download_url(
    md5_origin: &str,
    quality: u8,
    track_id: &str,
    media_version: &str,
) -> String {
    // Separator: U+00A4 (¤) – UTF-8: [0xC2, 0xA4]
    let sep = "\u{00A4}";
    let data = format!(
        "{}{}{}{}{}{}{}{}",
        md5_origin, sep, quality, sep, track_id, sep, media_version, sep
    );

    let data_bytes = data.as_bytes();
    let remainder = data_bytes.len() % 16;
    let pad_len = if remainder == 0 { 0 } else { 16 - remainder };

    let mut padded = data_bytes.to_vec();
    padded.extend(std::iter::repeat(b' ').take(pad_len));

    // AES-128 ECB: encrypt each 16-byte block independently
    let cipher = Aes128::new_from_slice(AES_KEY).expect("AES key is 16 bytes");
    for chunk in padded.chunks_exact_mut(16) {
        cipher.encrypt_block(Block::<Aes128>::from_mut_slice(chunk));
    }

    hex::encode(padded)
}

fn get_blowfish_key(track_id: &str) -> [u8; 16] {
    let hash = format!("{:x}", md5::compute(track_id.as_bytes()));
    let hash_bytes = hash.as_bytes();
    let mut key = [0u8; 16];
    for i in 0..16 {
        key[i] = hash_bytes[i] ^ hash_bytes[i + 16] ^ BF_SECRET[i];
    }
    key
}

fn decrypt_track(data: &[u8], track_id: &str) -> Vec<u8> {
    let key = get_blowfish_key(track_id);
    let mut result = Vec::with_capacity(data.len());

    for (i, chunk) in data.chunks(2048).enumerate() {
        if i % 3 == 0 && chunk.len() == 2048 {
            result.extend_from_slice(&decrypt_bf_cbc_chunk(chunk, &key));
        } else {
            result.extend_from_slice(chunk);
        }
    }

    result
}

/// Blowfish CBC decrypt a 2048-byte chunk with key and IV [0,1,2,3,4,5,6,7].
/// CBC is implemented manually because cbc::Decryptor enforces a fixed 56-byte key
/// while Blowfish::new_from_slice() accepts any 4–56 byte key.
fn decrypt_bf_cbc_chunk(chunk: &[u8], key: &[u8; 16]) -> Vec<u8> {
    let iv: [u8; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

    // Blowfish supports 4–56 byte keys via new_from_slice (big-endian, standard Blowfish)
    let bf: Blowfish<BigEndian> =
        Blowfish::new_from_slice(key).expect("16-byte key is valid for Blowfish");

    let mut result = Vec::with_capacity(chunk.len());
    let mut prev = iv;

    for block_bytes in chunk.chunks(8) {
        if block_bytes.len() < 8 {
            result.extend_from_slice(block_bytes);
            break;
        }

        // Save ciphertext for next IV
        let mut ct = [0u8; 8];
        ct.copy_from_slice(block_bytes);

        // Decrypt block in ECB mode
        let mut block: Block<Blowfish> = Default::default();
        block.copy_from_slice(block_bytes);
        bf.decrypt_block(&mut block);

        // XOR with previous ciphertext block (CBC mode)
        for j in 0..8 {
            block[j] ^= prev[j];
        }

        result.extend_from_slice(&block);
        prev = ct;
    }

    result
}

// ─── ARL file helpers ────────────────────────────────────────────────────────

pub fn save_arl(arl_file: &Path, arl: &str) -> Result<(), String> {
    if let Some(parent) = arl_file.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Impossible de creer le dossier: {e}"))?;
    }
    fs::write(arl_file, arl.trim()).map_err(|e| format!("Impossible d'ecrire l'ARL: {e}"))
}

pub fn load_arl(paths: &AppPaths) -> Option<String> {
    fs::read_to_string(&paths.deezer_arl_file)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn delete_arl(arl_file: &Path) -> Result<(), String> {
    if arl_file.exists() {
        fs::remove_file(arl_file)
            .map_err(|e| format!("Impossible de supprimer l'ARL: {e}"))?;
    }
    Ok(())
}
