use chrono::{DateTime, Local, Utc};
use chrono_tz::Tz;
use sage_core::{eval_expression, sha256_hex};
use sage_store::{NoteRecord, SageStore};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("Blocked by Local only mode: {0}")]
    LocalOnlyBlocked(String),
    #[error("Invalid input: {0}")]
    InvalidInput(String),
    #[error("Permission or path restriction: {0}")]
    PathBlocked(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),
    #[error("Store error: {0}")]
    Store(#[from] sage_store::StoreError),
    #[error("Clipboard error: {0}")]
    Clipboard(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDescriptor {
    pub name: String,
    pub category: String,
    pub description: String,
    pub cloud_required: bool,
}

pub fn builtin_tool_descriptors() -> Vec<ToolDescriptor> {
    let t = |name: &str, cat: &str, desc: &str, cloud: bool| ToolDescriptor {
        name: name.to_string(),
        category: cat.to_string(),
        description: desc.to_string(),
        cloud_required: cloud,
    };
    vec![
        t("get_current_datetime", "Clock", "Local date, weekday, time zone, and 12/24-hour time.", false),
        t("get_system_status", "System", "CPU, RAM, disk, network, and battery readings.", false),
        t("calculate", "Clock", "Safe recursive math parser (no code execution).", false),
        t("web_search", "Web", "DuckDuckGo search with cited links.", true),
        t("fetch_webpage", "Web", "Extract bounded text from a web page.", true),
        t("get_weather", "Web", "Open-Meteo weather with city disambiguation.", true),
        t("wikipedia_summary", "Web", "Short Wikipedia article summary and link.", true),
        t("open_website", "Web", "Resolve alias or HTTPS URL.", false),
        t("open_application", "Windows", "Resolve shortcut or alias and launch app.", false),
        t("media_control", "Media", "Volume, mute, play/pause, next/previous.", false),
        t("read_clipboard", "Files", "Read clipboard text after consent.", false),
        t("write_clipboard", "Files", "Replace clipboard text after preview.", false),
        t("list_directory", "Files", "List approved folder with types and sizes.", false),
        t("read_text_file", "Files", "Read bounded UTF-8 file from approved folder.", false),
        t("save_note", "Files", "Idempotent Markdown note append with undo.", false),
        t("take_screenshot", "Vision", "Capture primary screen and save PNG locally.", false),
        t("generate_image", "Media", "Generate an image with Gemini and save PNG locally.", true),
        t("world_clock", "Local MCP", "Compare two named IANA time zones.", false),
        t("top_processes", "Local MCP", "Top N processes ordered by memory.", false),
        t("network_summary", "Local MCP", "Local host and interface summary.", false),
        t("unit_convert", "Local MCP", "Convert between compatible unit families.", false),
        t("format_json", "Local MCP", "Validate and pretty-print JSON safely.", false),
    ]
}

pub fn get_current_datetime(now_utc: Option<DateTime<Utc>>) -> serde_json::Value {
    let dt: DateTime<Local> = now_utc.map(DateTime::from).unwrap_or_else(Local::now);
    json!({
        "iso": dt.to_rfc3339(),
        "date": dt.format("%Y-%m-%d").to_string(),
        "weekday": dt.format("%A").to_string(),
        "timeZone": dt.format("%Z (UTC%:z)").to_string(),
        "time24h": dt.format("%H:%M:%S").to_string(),
        "time12h": dt.format("%I:%M:%S %p").to_string(),
    })
}

pub fn calculate(expression: &str) -> Result<serde_json::Value, ToolError> {
    let val = eval_expression(expression).map_err(|e| ToolError::InvalidInput(e.to_string()))?;
    Ok(json!({ "expression": expression, "result": val }))
}

pub fn resolve_website_url(target: &str, aliases: &BTreeMap<String, String>) -> Result<String, ToolError> {
    let target = target.trim();
    let key = target.to_ascii_lowercase();
    let candidate = aliases.get(&key).cloned().unwrap_or_else(|| {
        if target.contains("://") {
            target.to_owned()
        } else {
            format!("https://{target}")
        }
    });
    let parsed = url::Url::parse(&candidate)
        .map_err(|e| ToolError::InvalidInput(format!("Invalid URL: {e}")))?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err(ToolError::InvalidInput(format!(
            "Unsupported URL scheme '{}'. Only https/http are allowed.",
            parsed.scheme()
        )));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ToolError::InvalidInput("Do not include credentials in URLs.".into()));
    }
    Ok(parsed.to_string())
}

/// Ensures `candidate` resolves inside one of the user-approved folders (blocking traversal/symlink escapes).
pub fn ensure_within_approved(candidate: &Path, approved_folders: &[String]) -> Result<PathBuf, ToolError> {
    let canon = candidate
        .canonicalize()
        .map_err(|e| ToolError::InvalidInput(format!("Path unavailable: {e}")))?;
    for root in approved_folders {
        if let Ok(canon_root) = Path::new(root).canonicalize() {
            if canon.starts_with(&canon_root) {
                return Ok(canon);
            }
        }
    }
    Err(ToolError::PathBlocked(
        "Path is outside approved folders. Add the folder in Settings → Storage first.".to_string(),
    ))
}

pub fn list_directory(dir: &Path, approved_folders: &[String]) -> Result<Vec<serde_json::Value>, ToolError> {
    let safe_dir = ensure_within_approved(dir, approved_folders)?;
    let mut items = Vec::new();
    for entry in std::fs::read_dir(&safe_dir)? {
        let entry = entry?;
        let p = entry.path();
        if ensure_within_approved(&p, approved_folders).is_err() {
            continue;
        }
        let meta = entry.metadata()?;
        items.push(json!({
            "name": entry.file_name().to_string_lossy(),
            "kind": if meta.is_dir() { "dir" } else { "file" },
            "sizeBytes": meta.len(),
        }));
    }
    Ok(items)
}

pub fn read_text_file(path: &Path, approved_folders: &[String], max_bytes: usize) -> Result<serde_json::Value, ToolError> {
    let safe = ensure_within_approved(path, approved_folders)?;
    let file = std::fs::File::open(&safe)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(ToolError::InvalidInput("Select a regular text file.".into()));
    }
    let mut bytes = Vec::new();
    file.take(max_bytes as u64).read_to_end(&mut bytes)?;
    let truncated = metadata.len() > bytes.len() as u64;
    let text = String::from_utf8_lossy(&bytes);
    Ok(json!({
        "path": safe.to_string_lossy(),
        "truncated": truncated,
        "totalBytes": metadata.len(),
        "content": text,
    }))
}

/// Idempotently appends Markdown text to `<notes_dir>/<filename>` and records hash-checked undo info.
pub fn save_note_append(
    store: &SageStore,
    request_id: &str,
    notes_dir: &Path,
    filename: &str,
    content: &str,
) -> Result<serde_json::Value, ToolError> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(ToolError::InvalidInput("Note text is empty. Supply text before saving.".into()));
    }
    let clean_name = Path::new(filename)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ToolError::InvalidInput("Invalid note filename.".into()))?;
    if clean_name != filename || filename.contains(['/', '\\', ':'])
        || !filename.to_ascii_lowercase().ends_with(".md") || filename.len() <= 3
    {
        return Err(ToolError::InvalidInput("Use a single Markdown filename such as Focus.md.".into()));
    }
    let payload_hash = sha256_hex(&format!("{clean_name}::{trimmed}"));

    if let Some(existing) = store.check_idempotency(request_id)? {
        if existing.payload_hash != payload_hash {
            return Err(ToolError::InvalidInput("Request ID already used with different note content.".into()));
        }
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&existing.result_json) {
            return Ok(val);
        }
    }

    std::fs::create_dir_all(notes_dir)?;
    let full_path = notes_dir.join(clean_name);
    reject_note_link(&full_path)?;
    let previous = if full_path.exists() {
        Some(std::fs::read_to_string(&full_path)?)
    } else {
        None
    };
    let pre_hash = sha256_hex(previous.as_deref().unwrap_or(""));
    let updated = match &previous {
        Some(existing) if !existing.is_empty() && !existing.ends_with('\n') => {
            format!("{existing}\n{trimmed}\n")
        }
        Some(existing) => format!("{existing}{trimmed}\n"),
        None => format!("{trimmed}\n"),
    };
    let post_hash = sha256_hex(&updated);
    std::fs::write(&full_path, &updated)?;

    let undo_id = sage_core::new_id("note");
    store.save_note_record(&NoteRecord {
        id: undo_id.clone(),
        path: full_path.to_string_lossy().to_string(),
        pre_hash,
        post_hash,
        previous_content: previous,
        appended_text: trimmed.to_string(),
        created_at: Utc::now(),
        undone: false,
    })?;

    let result = json!({
        "ok": true,
        "path": full_path.to_string_lossy(),
        "appended": trimmed,
        "undoToken": undo_id,
    });
    store.save_idempotency(request_id, &payload_hash, &result.to_string())?;
    Ok(result)
}

fn reject_note_link(path: &Path) -> Result<(), ToolError> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if !m.is_file() => Err(ToolError::PathBlocked("Notes must be regular files.".into())),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

pub fn undo_note_append(store: &SageStore, undo_token: &str) -> Result<String, ToolError> {
    let mut rec = store
        .get_note_record(undo_token)?
        .ok_or_else(|| ToolError::InvalidInput("Undo record not found.".into()))?;
    if rec.undone {
        return Ok("Note edit was already undone.".into());
    }
    reject_note_link(Path::new(&rec.path))?;
    let current = std::fs::read_to_string(&rec.path)?;
    if sha256_hex(&current) != rec.post_hash {
        return Err(ToolError::InvalidInput(
            "File changed since Sage wrote to it. Refusing unsafe undo.".into(),
        ));
    }
    match &rec.previous_content {
        Some(prev) => std::fs::write(&rec.path, prev)?,
        None => std::fs::remove_file(&rec.path)?,
    }
    rec.undone = true;
    store.save_note_record(&rec)?;
    Ok(format!("Restored {}", rec.path))
}

pub fn read_clipboard_text() -> Result<String, ToolError> {
    let mut cb = arboard::Clipboard::new().map_err(|e| ToolError::Clipboard(e.to_string()))?;
    cb.get_text().map_err(|e| ToolError::Clipboard(e.to_string()))
}

pub fn write_clipboard_text(text: &str) -> Result<(), ToolError> {
    let mut cb = arboard::Clipboard::new().map_err(|e| ToolError::Clipboard(e.to_string()))?;
    cb.set_text(text.to_string())
        .map_err(|e| ToolError::Clipboard(e.to_string()))
}

fn http_client() -> Result<reqwest::Client, ToolError> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("SageDesktop/", env!("CARGO_PKG_VERSION")))
        .build()?)
}

pub async fn web_search(query: &str, limit: usize, local_only: bool) -> Result<serde_json::Value, ToolError> {
    if local_only {
        return Err(ToolError::LocalOnlyBlocked(format!(
            "Web search blocked. Query preserved: '{query}'."
        )));
    }
    let encoded = urlencoding::encode(query);
    let url = format!("https://api.duckduckgo.com/?q={encoded}&format=json&no_html=1&skip_disambig=1");
    let json: serde_json::Value = http_client()?.get(&url).send().await?.json().await?;
    let mut results = Vec::new();
    if let (Some(text), Some(src)) = (json["AbstractText"].as_str(), json["AbstractURL"].as_str()) {
        if !text.is_empty() && !src.is_empty() {
            results.push(json!({
                "title": json["Heading"].as_str().unwrap_or(query),
                "url": src,
                "snippet": text,
            }));
        }
    }
    if let Some(topics) = json["RelatedTopics"].as_array() {
        for topic in topics {
            if results.len() >= limit.max(1) {
                break;
            }
            if let (Some(txt), Some(href)) = (topic["Text"].as_str(), topic["FirstURL"].as_str()) {
                results.push(json!({ "title": txt.chars().take(64).collect::<String>(), "url": href, "snippet": txt }));
            }
        }
    }
    Ok(json!({ "query": query, "results": results }))
}

// Only the general web fetcher uses this rule. Configured local MCP and Hermes servers
// have their own access checks and do not go through this path.
fn public_address(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(addr) => {
            let [a, b, c, _] = addr.octets();
            !(addr.is_private() || addr.is_loopback() || addr.is_link_local()
                || addr.is_documentation() || a == 0 || a >= 224
                || (a == 100 && (64..=127).contains(&b))
                || (a == 198 && matches!(b, 18 | 19))
                || (a == 192 && matches!((b, c), (0, 0) | (88, 99))))
        }
        IpAddr::V6(addr) => {
            let [a, b, ..] = addr.segments();
            (0x2000..=0x3fff).contains(&a)
                && a != 0x2002 && !(a == 0x2001 && (b < 0x200 || b == 0xdb8))
                && !(0x3ff0..=0x3fff).contains(&a)
        }
    }
}

async fn fetch_public_html(mut url: url::Url) -> Result<(url::Url, Vec<u8>, bool), ToolError> {
    const MAX_BYTES: usize = 2 * 1024 * 1024;
    for _ in 0..=5 {
        if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() {
            return Err(ToolError::InvalidInput("Expected a public HTTP(S) URL without credentials.".into()));
        }
        let port = url.port_or_known_default().ok_or_else(|| ToolError::InvalidInput("Missing port".into()))?;
        let addresses = match url.host() {
            Some(url::Host::Ipv4(ip)) => vec![SocketAddr::new(ip.into(), port)],
            Some(url::Host::Ipv6(ip)) => vec![SocketAddr::new(ip.into(), port)],
            Some(url::Host::Domain(name)) => tokio::net::lookup_host((name, port)).await?.collect(),
            None => return Err(ToolError::InvalidInput("Missing host".into())),
        };
        if addresses.is_empty() || !addresses.iter().all(|a| public_address(a.ip())) {
            return Err(ToolError::PathBlocked("Web fetch requires a public address.".into()));
        }
        // Bind this request to the checked answers. Validate every redirect separately.
        let mut client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("SageDesktop/", env!("CARGO_PKG_VERSION")));
        if let Some(domain) = url.domain() {
            client = client.resolve_to_addrs(domain, &addresses);
        }
        let mut response = client.build()?.get(url.clone()).send().await?.error_for_status()?;
        if response.status().is_redirection() {
            url = response.headers().get(reqwest::header::LOCATION).and_then(|h| h.to_str().ok())
                .and_then(|location| url.join(location).ok())
                .ok_or_else(|| ToolError::InvalidInput("Invalid redirect".into()))?;
            continue;
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            let remaining = MAX_BYTES - body.len();
            body.extend_from_slice(&chunk[..remaining.min(chunk.len())]);
            if chunk.len() > remaining {
                return Ok((url, body, true));
            }
        }
        return Ok((url, body, false));
    }
    Err(ToolError::InvalidInput("Too many redirects".into()))
}

pub async fn fetch_webpage(raw_url: &str, max_chars: usize, local_only: bool) -> Result<serde_json::Value, ToolError> {
    if local_only {
        return Err(ToolError::LocalOnlyBlocked("Web fetch blocked in Local only mode.".into()));
    }
    let safe_url = resolve_website_url(raw_url, &BTreeMap::new())?;
    let url = url::Url::parse(&safe_url).map_err(|e| ToolError::InvalidInput(e.to_string()))?;
    let (url, bytes, capped) = tokio::time::timeout(Duration::from_secs(15), fetch_public_html(url))
        .await.map_err(|_| ToolError::InvalidInput("Web fetch timed out".into()))??;
    let text = strip_html_tags(&String::from_utf8_lossy(&bytes));
    let safe_url = url.as_str();
    let truncated = capped || text.chars().count() > max_chars;
    let body: String = text.chars().take(max_chars).collect();
    Ok(json!({ "url": safe_url, "truncated": truncated, "content": body }))
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len() / 2);
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub async fn wikipedia_summary(topic: &str, local_only: bool) -> Result<serde_json::Value, ToolError> {
    if local_only {
        return Err(ToolError::LocalOnlyBlocked("Wikipedia lookup blocked in Local only mode.".into()));
    }
    let normalized = topic.trim().replace(' ', "_");
    let slug = urlencoding::encode(&normalized);
    let url = format!("https://en.wikipedia.org/api/rest_v1/page/summary/{slug}");
    let resp = http_client()?.get(&url).send().await?;
    if resp.status().as_u16() == 404 {
        return Ok(json!({ "found": false, "topic": topic, "message": "No Wikipedia article found for that topic." }));
    }
    let val: serde_json::Value = resp.json().await?;
    Ok(json!({
        "found": true,
        "title": val["title"].as_str().unwrap_or(topic),
        "extract": val["extract"].as_str().unwrap_or(""),
        "url": val["content_urls"]["desktop"]["page"].as_str().unwrap_or(""),
    }))
}

pub async fn get_weather(city: &str, local_only: bool) -> Result<serde_json::Value, ToolError> {
    if local_only {
        return Err(ToolError::LocalOnlyBlocked("Weather lookup blocked in Local only mode.".into()));
    }
    let geo_url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=3&language=en&format=json",
        urlencoding::encode(city)
    );
    let geo: serde_json::Value = http_client()?.get(&geo_url).send().await?.json().await?;
    let Some(places) = geo["results"].as_array() else {
        return Ok(json!({ "found": false, "message": format!("No location found matching '{city}'.") }));
    };
    if places.is_empty() {
        return Ok(json!({ "found": false, "message": format!("No location found matching '{city}'.") }));
    }
    if places.len() > 1 {
        let opts: Vec<_> = places
            .iter()
            .map(|p| format!("{}, {}", p["name"].as_str().unwrap_or(""), p["country"].as_str().unwrap_or("")))
            .collect();
        // Return top match alongside disambiguation list so user sees similarly named places.
        let p = &places[0];
        let lat = p["latitude"].as_f64().unwrap_or(0.0);
        let lon = p["longitude"].as_f64().unwrap_or(0.0);
        let forecast = fetch_meteo(lat, lon).await?;
        return Ok(json!({
            "found": true,
            "location": opts[0],
            "otherMatches": &opts[1..],
            "weather": forecast,
        }));
    }
    let p = &places[0];
    let forecast = fetch_meteo(p["latitude"].as_f64().unwrap_or(0.0), p["longitude"].as_f64().unwrap_or(0.0)).await?;
    Ok(json!({
        "found": true,
        "location": format!("{}, {}", p["name"].as_str().unwrap_or(""), p["country"].as_str().unwrap_or("")),
        "otherMatches": [],
        "weather": forecast,
    }))
}

async fn fetch_meteo(lat: f64, lon: f64) -> Result<serde_json::Value, ToolError> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,relative_humidity_2m,wind_speed_10m"
    );
    let data: serde_json::Value = http_client()?.get(&url).send().await?.json().await?;
    Ok(json!({
        "time": data["current"]["time"],
        "temperatureC": data["current"]["temperature_2m"],
        "humidityPct": data["current"]["relative_humidity_2m"],
        "windKmh": data["current"]["wind_speed_10m"],
    }))
}

// --- The 5 rebuilt Rust Local MCP Utilities ---

pub fn mcp_world_clock(zone_a: &str, zone_b: &str, instant_utc: Option<DateTime<Utc>>) -> Result<serde_json::Value, ToolError> {
    let tz_a: Tz = zone_a
        .parse()
        .map_err(|_| ToolError::InvalidInput(format!("Invalid IANA time zone: '{zone_a}'")))?;
    let tz_b: Tz = zone_b
        .parse()
        .map_err(|_| ToolError::InvalidInput(format!("Invalid IANA time zone: '{zone_b}'")))?;
    let now = instant_utc.unwrap_or_else(Utc::now);
    let a = now.with_timezone(&tz_a);
    let b = now.with_timezone(&tz_b);
    Ok(json!({
        "utc": now.to_rfc3339(),
        "zoneA": { "zone": zone_a, "date": a.format("%Y-%m-%d").to_string(), "time": a.format("%H:%M:%S").to_string() },
        "zoneB": { "zone": zone_b, "date": b.format("%Y-%m-%d").to_string(), "time": b.format("%H:%M:%S").to_string() },
    }))
}

pub fn mcp_top_processes(limit: usize) -> serde_json::Value {
    json!({ "processes": sage_windows::list_top_processes(limit) })
}

pub fn mcp_network_summary() -> serde_json::Value {
    sage_windows::list_network_summary()
}

pub fn mcp_unit_convert(value: f64, from: &str, to: &str) -> Result<serde_json::Value, ToolError> {
    let f = from.trim().to_ascii_lowercase();
    let t = to.trim().to_ascii_lowercase();
    let result = match (f.as_str(), t.as_str()) {
        ("c" | "celsius", "f" | "fahrenheit") => value * 9.0 / 5.0 + 32.0,
        ("f" | "fahrenheit", "c" | "celsius") => (value - 32.0) * 5.0 / 9.0,
        ("c" | "celsius", "k" | "kelvin") => value + 273.15,
        ("k" | "kelvin", "c" | "celsius") => value - 273.15,
        ("km", "mi" | "miles") => value * 0.621371,
        ("mi" | "miles", "km") => value / 0.621371,
        ("m", "ft" | "feet") => value * 3.28084,
        ("ft" | "feet", "m") => value / 3.28084,
        ("kg", "lb" | "lbs") => value * 2.20462,
        ("lb" | "lbs", "kg") => value / 2.20462,
        ("gb", "mb") => value * 1024.0,
        ("mb", "gb") => value / 1024.0,
        (a, b) if a == b => value,
        _ => {
            return Err(ToolError::InvalidInput(format!(
                "Cannot convert between incompatible units '{from}' and '{to}'."
            )))
        }
    };
    Ok(json!({ "input": value, "from": from, "to": to, "result": (result * 10000.0).round() / 10000.0 }))
}

pub fn mcp_format_json(raw: &str) -> Result<serde_json::Value, ToolError> {
    let parsed: serde_json::Value = serde_json::from_str(raw)
        .map_err(|e| ToolError::InvalidInput(format!("Malformed JSON (original preserved): {e}")))?;
    let formatted = serde_json::to_string_pretty(&parsed)
        .map_err(|e| ToolError::InvalidInput(e.to_string()))?;
    Ok(json!({ "formatted": formatted }))
}

/// Generates an image using the Gemini Developer API (`generateContent` with `IMAGE` modality)
/// and writes it into `<output_dir>/Images`. Keeps the API key in the `x-goog-api-key` header.
pub async fn generate_image_gemini(
    api_key: &str,
    prompt: &str,
    output_dir: &Path,
    local_only: bool,
) -> Result<serde_json::Value, ToolError> {
    use base64::{engine::general_purpose::STANDARD, Engine};

    if local_only {
        return Err(ToolError::LocalOnlyBlocked(
            "Image generation blocked in Offline mode.".into(),
        ));
    }
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return Err(ToolError::InvalidInput("Image prompt is empty.".into()));
    }
    if api_key.trim().is_empty() {
        return Err(ToolError::InvalidInput(
            "Save a Gemini API key in Connections first.".into(),
        ));
    }
    let client = http_client()?;
    let body = json!({
        "contents": [{ "parts": [{ "text": trimmed }] }],
        "generationConfig": { "responseModalities": ["IMAGE", "TEXT"] }
    });
    let mut last_err = String::from("No image model returned image bytes.");
    for model in ["gemini-2.5-flash-image", "gemini-2.0-flash-exp-image-generation"] {
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
        );
        let resp = match client
            .post(&url)
            .header("x-goog-api-key", api_key.trim())
            .json(&body)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                last_err = e.to_string();
                continue;
            }
        };
        if !resp.status().is_success() {
            let status = resp.status();
            let err_txt = resp.text().await.unwrap_or_default();
            last_err = format!("{model} returned HTTP {status}: {}", err_txt.chars().take(180).collect::<String>());
            continue;
        }
        let val: serde_json::Value = resp.json().await?;
        let parts = val["candidates"][0]["content"]["parts"].as_array();
        if let Some(parts) = parts {
            for part in parts {
                let inline = part.get("inlineData").or_else(|| part.get("inline_data"));
                if let Some(b64) = inline.and_then(|d| d["data"].as_str()) {
                    let bytes = STANDARD
                        .decode(b64)
                        .map_err(|e| ToolError::InvalidInput(format!("Invalid image data: {e}")))?;
                    let mime = inline
                        .and_then(|d| d["mimeType"].as_str().or_else(|| d["mime_type"].as_str()))
                        .unwrap_or("image/png");
                    let ext = if mime.contains("jpeg") || mime.contains("jpg") {
                        "jpg"
                    } else if mime.contains("webp") {
                        "webp"
                    } else {
                        "png"
                    };
                    let images_dir = output_dir.join("Images");
                    std::fs::create_dir_all(&images_dir)?;
                    let out_path = images_dir.join(format!(
                        "sage_img_{}.{ext}",
                        Local::now().format("%Y%m%d_%H%M%S")
                    ));
                    std::fs::write(&out_path, &bytes)?;
                    return Ok(json!({
                        "ok": true,
                        "model": model,
                        "path": out_path.to_string_lossy(),
                        "bytes": bytes.len(),
                        "mimeType": mime,
                    }));
                }
            }
        }
    }
    Err(ToolError::InvalidInput(last_err))
}

pub fn validate_power_action(action: &str) -> Result<(), String> {
    match action {
        "lock" | "sleep" | "restart" | "shutdown" => Ok(()),
        _ => Err("Unknown power action".into()),
    }
}
pub fn get_active_window() -> serde_json::Value {
    if let Some(window) = sage_windows::active_window() {
        json!(window)
    } else {
        let (title, process) = sage_windows::get_active_window_summary();
        json!({"title":title,"processName":process})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn power_actions_are_an_allowlist() {
        for name in ["lock", "sleep", "restart", "shutdown"] {
            assert!(validate_power_action(name).is_ok())
        }
        for name in ["", "restart /f", "shutdown now"] {
            assert!(validate_power_action(name).is_err())
        }
    }

    #[test]
    fn unit_convert_and_json_format_and_world_clock() {
        let c2f = mcp_unit_convert(0.0, "celsius", "fahrenheit").unwrap();
        assert_eq!(c2f["result"].as_f64().unwrap(), 32.0);
        assert!(mcp_unit_convert(10.0, "celsius", "km").is_err());

        let fmt = mcp_format_json("{\"b\":1,\"a\":{\"x\":true}}").unwrap();
        assert!(fmt["formatted"].as_str().unwrap().contains('\n'));
        assert!(mcp_format_json("{bad").is_err());

        let dt = DateTime::parse_from_rfc3339("2026-12-25T23:30:00Z").unwrap().with_timezone(&Utc);
        let wc = mcp_world_clock("UTC", "Asia/Tokyo", Some(dt)).unwrap();
        assert_eq!(wc["zoneA"]["date"], "2026-12-25");
        assert_eq!(wc["zoneB"]["date"], "2026-12-26");
        assert!(mcp_world_clock("Invalid/Zone", "UTC", Some(dt)).is_err());
    }

    #[test]
    fn website_rejects_bad_scheme() {
        assert!(resolve_website_url("javascript:alert(1)", &BTreeMap::new()).is_err());
    }

    #[test]
    fn public_address_filter_covers_both_ip_families() {
        for ip in ["127.0.0.1", "10.0.0.1", "172.16.0.1", "192.168.1.1", "100.64.1.1",
                   "169.254.1.1", "::1", "::ffff:127.0.0.1", "fd00::1", "fe80::1"] {
            assert!(!public_address(ip.parse().unwrap()), "{ip}");
        }
        assert!(public_address("8.8.8.8".parse().unwrap()));
        assert!(public_address("2606:4700:4700::1111".parse().unwrap()));
    }

    #[test]
    fn note_append_idempotency_and_undo() {
        let store = SageStore::open_in_memory().unwrap();
        let dir = std::env::temp_dir().join(format!("sage-note-test-{}", Utc::now().timestamp_nanos_opt().unwrap_or(0)));
        for name in ["../other.md", "file.exe", "note:stream.md"] {
            assert!(save_note_append(&store, "bad", &dir, name, "Test").is_err());
        }
        let r1 = save_note_append(&store, "req-note-1", &dir, "Focus.md", "Plan sprint").unwrap();
        let r2 = save_note_append(&store, "req-note-1", &dir, "Focus.md", "Plan sprint").unwrap();
        assert_eq!(r1["undoToken"], r2["undoToken"]);
        let content = std::fs::read_to_string(dir.join("Focus.md")).unwrap();
        assert_eq!(content.matches("Plan sprint").count(), 1);
        let preview = read_text_file(&dir.join("Focus.md"), &[dir.to_string_lossy().into_owned()], 4).unwrap();
        assert_eq!(preview["content"], "Plan");
        assert_eq!(preview["totalBytes"], content.len());
        assert_eq!(preview["truncated"], true);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("Focus.md"), dir.join("Link.md")).unwrap();
            assert!(save_note_append(&store, "link", &dir, "Link.md", "Test").is_err());
        }
        let tok = r1["undoToken"].as_str().unwrap();
        undo_note_append(&store, tok).unwrap();
        assert!(!dir.join("Focus.md").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
