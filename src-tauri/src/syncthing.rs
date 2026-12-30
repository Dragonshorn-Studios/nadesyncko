use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use regex::Regex;
use reqwest::{Method, StatusCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{Error, Result};

#[derive(Debug, Clone)]
pub struct SyncthingClient {
    base: String,
    api_key: String,
    client: reqwest::Client,
    event_client: reqwest::Client,
}

impl SyncthingClient {
    pub fn new(port: u16, api_key: impl Into<String>) -> Result<Self> {
        let client = reqwest::Client::builder()
            .user_agent(concat!("nadesyncko/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(15))
            .build()?;
        let event_client = reqwest::Client::builder()
            .user_agent(concat!("nadesyncko/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(35))
            .build()?;
        Ok(Self {
            base: format!("http://127.0.0.1:{port}"),
            api_key: api_key.into(),
            client,
            event_client,
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base
    }

    fn url(&self, path: &str) -> String {
        format!(
            "{}/rest/{}",
            self.base.trim_end_matches('/'),
            path.trim_start_matches('/')
        )
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<reqwest::Response> {
        let mut request = self
            .client
            .request(method, self.url(path))
            .header("X-API-Key", &self.api_key);
        if let Some(body) = body {
            request = request.json(&body);
        }
        Self::check_response(request.send().await?).await
    }

    async fn check_response(response: reqwest::Response) -> Result<reqwest::Response> {
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let text = response.text().await.unwrap_or_default();
        let detail = text.trim().chars().take(260).collect::<String>();
        let detail = if detail.is_empty() {
            status
                .canonical_reason()
                .unwrap_or("request failed")
                .to_string()
        } else {
            detail
        };
        Err(Error::syncthing_api(format!(
            "Syncthing answered {status}: {detail}"
        )))
    }

    async fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let response = self.send(Method::GET, path, None).await?;
        Ok(response.json::<T>().await?)
    }

    async fn empty(&self, method: Method, path: &str) -> Result<()> {
        self.send(method, path, None).await.map(|_| ())
    }

    async fn json_no_reply(&self, method: Method, path: &str, body: Value) -> Result<()> {
        self.send(method, path, Some(body)).await.map(|_| ())
    }

    pub async fn ping(&self) -> Result<()> {
        self.get_json::<Value>("system/ping").await.map(|_| ())
    }

    pub async fn system_status(&self) -> Result<SystemStatus> {
        self.get_json("system/status").await
    }

    pub async fn version(&self) -> Result<VersionInfo> {
        self.get_json("system/version").await
    }

    pub async fn connections(&self) -> Result<ConnectionsResponse> {
        self.get_json("system/connections").await
    }

    pub async fn discovery(&self) -> Result<HashMap<String, Vec<String>>> {
        let entries = self
            .get_json::<HashMap<String, DiscoveryCacheEntry>>("system/discovery")
            .await?;
        Ok(entries
            .into_iter()
            .map(|(device, entry)| (device, entry.addresses()))
            .collect())
    }

    pub async fn folders(&self) -> Result<Vec<FolderConfig>> {
        self.get_json("config/folders").await
    }

    pub async fn devices(&self) -> Result<Vec<DeviceConfig>> {
        self.get_json("config/devices").await
    }

    pub async fn folder_status(&self, id: &str) -> Result<FolderStatus> {
        validate_folder_id(id)?;
        self.get_json(&format!("db/status?folder={id}")).await
    }

    pub async fn completion(
        &self,
        folder: Option<&str>,
        device: Option<&str>,
    ) -> Result<Completion> {
        let mut query = String::from("db/completion?");
        if let Some(folder) = folder {
            validate_folder_id(folder)?;
            query.push_str("folder=");
            query.push_str(folder);
        }
        if let Some(device) = device {
            validate_device_id(device)?;
            if !query.ends_with('?') {
                query.push('&');
            }
            query.push_str("device=");
            query.push_str(device);
        }
        self.get_json(&query).await
    }

    pub async fn folder_stats(&self) -> Result<HashMap<String, FolderStats>> {
        self.get_json("stats/folder").await
    }

    pub async fn device_stats(&self) -> Result<HashMap<String, DeviceStats>> {
        self.get_json("stats/device").await
    }

    pub async fn system_errors(&self) -> Result<Vec<SystemErrorEntry>> {
        let value: SystemErrorsResponse = self.get_json("system/error").await?;
        Ok(value.errors.unwrap_or_default())
    }

    pub async fn pending_devices(&self) -> Result<HashMap<String, PendingDevice>> {
        self.get_json("cluster/pending/devices").await
    }

    pub async fn pending_folders(&self) -> Result<HashMap<String, PendingFolder>> {
        self.get_json("cluster/pending/folders").await
    }

    pub async fn restart_required(&self) -> Result<bool> {
        #[derive(Deserialize)]
        struct RestartRequired {
            #[serde(rename = "restartRequired")]
            restart_required: bool,
        }
        Ok(self
            .get_json::<RestartRequired>("config/restart-required")
            .await?
            .restart_required)
    }

    pub async fn scan(&self, folder: Option<&str>) -> Result<()> {
        self.scan_paths(folder, &[]).await
    }

    pub async fn scan_paths(&self, folder: Option<&str>, paths: &[String]) -> Result<()> {
        // Syncthing waits for the scan to finish before sending response headers.
        let request = self.scan_request(folder, paths)?;
        let response = request.send().await.map_err(|error| {
            if error.is_connect() {
                Error::unavailable("Could not reach Syncthing. Check that the sync engine is running.")
            } else if error.is_timeout() {
                Error::unavailable("Syncthing did not confirm the scan within 10 minutes. It may still be running. Check the folder status before retrying.")
            } else {
                Error::unavailable(format!("Could not confirm the scan. {}", error.without_url()))
            }
        })?;
        Self::check_response(response).await.map(|_| ())
    }

    fn scan_request(
        &self,
        folder: Option<&str>,
        paths: &[String],
    ) -> Result<reqwest::RequestBuilder> {
        let mut path = String::from("db/scan");
        if let Some(id) = folder {
            validate_folder_id(id)?;
            path.push_str(&format!("?folder={id}"));
            let folder_only = path.len();
            for sub in paths {
                path.push_str("&sub=");
                path.push_str(&query_encode(sub));
                // Keep one folder scan for very large batches instead of an oversized URL.
                if path.len() > 64 * 1024 {
                    path.truncate(folder_only);
                    break;
                }
            }
        } else if !paths.is_empty() {
            return Err(Error::invalid_request("Scanning paths requires a folder."));
        }
        Ok(self
            .client
            .post(self.url(&path))
            .header("X-API-Key", &self.api_key)
            .timeout(Duration::from_secs(600)))
    }

    pub async fn browse_folder(
        &self,
        folder: &str,
        prefix: &str,
    ) -> Result<Vec<FolderBrowseEntry>> {
        validate_folder_id(folder)?;
        validate_browse_prefix(prefix)?;
        let mut path = format!("db/browse?folder={}&levels=0", query_encode(folder));
        if !prefix.is_empty() {
            path.push_str("&prefix=");
            path.push_str(&query_encode(prefix));
        }
        self.get_json(&path).await
    }

    pub async fn folder_need(&self, folder: &str) -> Result<FolderNeed> {
        validate_folder_id(folder)?;
        self.get_json(&format!(
            "db/need?folder={}&page=1&perpage=32",
            query_encode(folder)
        ))
        .await
    }

    pub async fn file_info(&self, folder: &str, file: &str) -> Result<DbFileInfo> {
        validate_folder_id(folder)?;
        validate_browse_prefix(file)?;
        self.get_json(&format!(
            "db/file?folder={}&file={}",
            query_encode(folder),
            query_encode(file)
        ))
        .await
    }

    pub async fn folder_errors(&self, folder: &str) -> Result<FolderErrors> {
        self.error_page(folder, 1, 40).await
    }

    pub async fn error_page(&self, folder: &str, page: u32, size: u32) -> Result<FolderErrors> {
        validate_folder_id(folder)?;
        self.get_json(&format!(
            "folder/errors?folder={}&page={page}&perpage={size}",
            query_encode(folder)
        ))
        .await
    }

    pub async fn folder_path(&self, folder: &str) -> Result<String> {
        validate_folder_id(folder)?;
        let config = self
            .get_json::<Value>(&format!("config/folders/{}", query_encode(folder)))
            .await?;
        config
            .get("path")
            .and_then(Value::as_str)
            .filter(|path| !path.trim().is_empty())
            .map(str::to_string)
            .ok_or_else(|| {
                Error::not_found("Syncthing did not report a local path for that folder.")
            })
    }

    pub async fn recent_events(&self, limit: usize) -> Result<Vec<SyncthingEvent>> {
        self.get_json(&format!("events?since=0&limit={limit}"))
            .await
    }

    pub async fn pause_device(&self, device: Option<&str>) -> Result<()> {
        if let Some(id) = device {
            validate_device_id(id)?;
        }
        let path = device
            .map(|id| format!("system/pause?device={id}"))
            .unwrap_or_else(|| "system/pause".into());
        self.empty(Method::POST, &path).await
    }

    pub async fn resume_device(&self, device: Option<&str>) -> Result<()> {
        if let Some(id) = device {
            validate_device_id(id)?;
        }
        let path = device
            .map(|id| format!("system/resume?device={id}"))
            .unwrap_or_else(|| "system/resume".into());
        self.empty(Method::POST, &path).await
    }

    pub async fn restart(&self) -> Result<()> {
        self.empty(Method::POST, "system/restart").await
    }

    pub async fn shutdown(&self) -> Result<()> {
        self.empty(Method::POST, "system/shutdown").await
    }

    pub async fn add_folder(&self, input: NewFolder) -> Result<()> {
        validate_folder_id(&input.id)?;
        if input.label.trim().is_empty() {
            return Err(Error::invalid_request("The folder label cannot be empty."));
        }
        if input.path.trim().is_empty() {
            return Err(Error::invalid_request("Choose a folder path."));
        }
        let mut template = self.get_json::<Value>("config/defaults/folder").await?;
        template["id"] = json!(input.id);
        template["label"] = json!(input.label.trim());
        template["path"] = json!(input.path);
        template["type"] = json!(input.folder_type.as_str());
        template["devices"] = json!(input
            .device_ids
            .iter()
            .map(|id| json!({ "deviceID": id, "encryptionPassword": "" }))
            .collect::<Vec<_>>());
        self.json_no_reply(Method::POST, "config/folders", template)
            .await
    }

    pub async fn set_folder_paused(&self, id: &str, paused: bool) -> Result<()> {
        validate_folder_id(id)?;
        self.json_no_reply(
            Method::PATCH,
            &format!("config/folders/{id}"),
            json!({ "paused": paused }),
        )
        .await
    }

    pub async fn remove_folder(&self, id: &str) -> Result<()> {
        validate_folder_id(id)?;
        self.empty(Method::DELETE, &format!("config/folders/{id}"))
            .await
    }

    pub async fn share_folder(&self, folder_id: &str, device_id: &str, share: bool) -> Result<()> {
        validate_folder_id(folder_id)?;
        validate_device_id(device_id)?;
        let mut folder = self
            .get_json::<Value>(&format!("config/folders/{folder_id}"))
            .await?;
        let mut devices = folder
            .get("devices")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        devices.retain(|entry| entry.get("deviceID").and_then(Value::as_str) != Some(device_id));
        if share {
            devices.push(json!({ "deviceID": device_id, "encryptionPassword": "" }));
        }
        folder["devices"] = json!(devices);
        self.json_no_reply(
            Method::PATCH,
            &format!("config/folders/{folder_id}"),
            json!({ "devices": devices }),
        )
        .await
    }

    pub async fn add_device(&self, input: NewDevice) -> Result<()> {
        let device_id = normalize_device_id(&input.device_id)?;
        if input.name.trim().is_empty() {
            return Err(Error::invalid_request("The device name cannot be empty."));
        }
        if device_id == self.system_status().await?.my_id {
            return Err(Error::invalid_request(
                "That is this device's own ID. Add the ID of another machine instead.",
            ));
        }
        let mut template = self.get_json::<Value>("config/defaults/device").await?;
        template["deviceID"] = json!(device_id);
        template["name"] = json!(input.name.trim());
        self.json_no_reply(Method::POST, "config/devices", template)
            .await
    }

    pub async fn set_device_paused(&self, id: &str, paused: bool) -> Result<()> {
        validate_device_id(id)?;
        self.json_no_reply(
            Method::PATCH,
            &format!("config/devices/{id}"),
            json!({ "paused": paused }),
        )
        .await
    }

    pub async fn remove_device(&self, id: &str) -> Result<()> {
        validate_device_id(id)?;
        self.empty(Method::DELETE, &format!("config/devices/{id}"))
            .await
    }

    pub async fn events_since(&self, since: u64) -> Result<Vec<SyncthingEvent>> {
        let path = format!("events?since={since}&timeout=20");
        let request = self
            .event_client
            .get(self.url(&path))
            .header("X-API-Key", &self.api_key);
        let response = request.send().await?;
        if response.status() != StatusCode::OK {
            return Err(Error::syncthing_api(format!(
                "Syncthing events answered {}",
                response.status()
            )));
        }
        Ok(response.json::<Vec<SyncthingEvent>>().await?)
    }

    pub async fn latest_event_id(&self) -> Result<u64> {
        let events = self
            .get_json::<Vec<SyncthingEvent>>("events?since=0&limit=1")
            .await?;
        Ok(events.iter().map(|event| event.id).max().unwrap_or(0))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewFolder {
    pub id: String,
    pub label: String,
    pub path: String,
    pub folder_type: FolderType,
    pub device_ids: Vec<String>,
}

fn deserialize_null_default<'de, D, T>(deserializer: D) -> std::result::Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Option::<T>::deserialize(deserializer).map(Option::unwrap_or_default)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FolderBrowseEntry {
    pub name: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    pub size: u64,
    pub mod_time: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub children: Vec<FolderBrowseEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FolderNeedFile {
    pub name: String,
    pub size: u64,
    pub modified: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FolderNeed {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub progress: Vec<FolderNeedFile>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub queued: Vec<FolderNeedFile>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub rest: Vec<FolderNeedFile>,
    pub page: u32,
    pub perpage: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FolderErrorEntry {
    pub path: String,
    pub error: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FolderErrors {
    pub folder: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub errors: Vec<FolderErrorEntry>,
    pub page: u32,
    pub perpage: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DbFileEntry {
    pub size: u64,
    pub num_blocks: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DbFileInfo {
    pub global: Option<DbFileEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferItem {
    pub folder_id: String,
    pub folder_label: String,
    pub device_id: String,
    pub device_name: String,
    pub path: String,
    pub size: Option<u64>,
    pub blocks_done: u32,
    pub total_blocks: u32,
    pub state: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferSnapshot {
    pub incoming: Vec<TransferItem>,
    pub remote: Vec<TransferItem>,
    pub updated_at_unix: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FolderType {
    SendReceive,
    SendOnly,
    ReceiveOnly,
}

impl FolderType {
    fn as_str(self) -> &'static str {
        match self {
            Self::SendReceive => "sendreceive",
            Self::SendOnly => "sendonly",
            Self::ReceiveOnly => "receiveonly",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewDevice {
    pub device_id: String,
    pub name: String,
}

fn query_encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year as i64;
    era * 146_097 + day_of_era - 719_468
}

fn rfc3339_unix(value: &str) -> Option<u64> {
    if value.len() < 20 {
        return None;
    }
    let year = value.get(0..4)?.parse::<i64>().ok()?;
    let month = value.get(5..7)?.parse::<u32>().ok()?;
    let day = value.get(8..10)?.parse::<u32>().ok()?;
    let hour = value.get(11..13)?.parse::<i64>().ok()?;
    let minute = value.get(14..16)?.parse::<i64>().ok()?;
    let second = value.get(17..19)?.parse::<i64>().ok()?;
    let local = days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
    let unix = if value.ends_with('Z') {
        local
    } else {
        let zone_start = value.rfind(['+', '-'])?;
        if zone_start < 19 || zone_start + 6 > value.len() {
            return None;
        }
        let zone = value.get(zone_start..zone_start + 6)?;
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        let hours = zone.get(1..3)?.parse::<i64>().ok()?;
        let minutes = zone.get(4..6)?.parse::<i64>().ok()?;
        local - sign * (hours * 3600 + minutes * 60)
    };
    u64::try_from(unix).ok()
}

fn validate_browse_prefix(prefix: &str) -> Result<()> {
    if prefix.is_empty() {
        return Ok(());
    }
    let invalid = prefix.starts_with('/')
        || prefix.contains('\\')
        || prefix
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..");
    if invalid {
        return Err(Error::invalid_request(
            "Browse paths must be relative paths inside the Syncthing folder.",
        ));
    }
    Ok(())
}

pub fn validate_folder_id(id: &str) -> Result<()> {
    let valid = Regex::new(r"^[a-z0-9][a-z0-9_-]{0,63}$")
        .expect("valid regex")
        .is_match(id);
    if valid {
        Ok(())
    } else {
        Err(Error::invalid_request(
            "Folder IDs may contain lowercase letters, numbers, dashes and underscores.",
        ))
    }
}

pub fn validate_device_id(id: &str) -> Result<()> {
    normalize_device_id(id).map(|_| ())
}

pub fn normalize_device_id(id: &str) -> Result<String> {
    let normalized = id.trim().to_ascii_uppercase();
    let valid = Regex::new(r"^[A-Z2-7]{7}(-[A-Z2-7]{7}){7}$")
        .expect("valid regex")
        .is_match(&normalized);
    if valid {
        Ok(normalized)
    } else {
        Err(Error::invalid_request(
            "That is not a valid Syncthing device ID.",
        ))
    }
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SystemStatus {
    #[serde(rename = "myID")]
    pub my_id: String,
    pub uptime: u64,
    pub discovery_enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VersionInfo {
    pub arch: String,
    pub long_version: String,
    pub os: String,
    pub version: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConnectionSummary {
    pub address: String,
    pub at: String,
    pub client_version: String,
    pub connected: bool,
    pub in_bytes_total: u64,
    pub is_local: bool,
    pub out_bytes_total: u64,
    pub paused: bool,
    pub started_at: String,
    #[serde(rename = "type")]
    pub connection_type: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConnectionTotals {
    pub at: String,
    pub in_bytes_total: u64,
    pub out_bytes_total: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConnectionsResponse {
    pub connections: HashMap<String, ConnectionSummary>,
    pub total: ConnectionTotals,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FolderDeviceConfig {
    #[serde(rename = "deviceID")]
    pub device_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FolderConfig {
    pub id: String,
    pub label: String,
    pub path: String,
    #[serde(rename = "type")]
    pub folder_type: String,
    pub paused: bool,
    pub devices: Vec<FolderDeviceConfig>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DeviceConfig {
    #[serde(rename = "deviceID")]
    pub device_id: String,
    pub name: String,
    pub addresses: Vec<String>,
    pub paused: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FolderStatus {
    pub global_bytes: u64,
    pub global_files: u64,
    pub global_total_items: u64,
    pub in_sync_bytes: u64,
    pub in_sync_files: u64,
    pub local_bytes: u64,
    pub local_files: u64,
    pub need_bytes: u64,
    pub need_total_items: u64,
    pub pull_errors: u64,
    pub receive_only_changed_bytes: u64,
    pub receive_only_changed_total_items: u64,
    pub state: String,
    pub state_changed: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Completion {
    pub completion: f64,
    pub global_bytes: u64,
    pub need_bytes: u64,
    pub global_items: u64,
    pub need_items: u64,
    pub need_deletes: u64,
    pub remote_state: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LastFile {
    pub filename: String,
    pub at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FolderStats {
    pub last_scan: String,
    pub last_file: Option<LastFile>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DeviceStats {
    pub last_seen: String,
    pub last_connection_duration_s: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemErrorEntry {
    pub when: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct SystemErrorsResponse {
    errors: Option<Vec<SystemErrorEntry>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PendingDevice {
    pub time: String,
    pub name: String,
    pub address: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PendingFolderOffer {
    pub time: String,
    pub label: String,
    pub receive_encrypted: bool,
    pub remote_encrypted: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PendingFolder {
    pub offered_by: HashMap<String, PendingFolderOffer>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum DiscoveryCacheEntry {
    Current { addresses: Vec<String> },
    Legacy(Vec<String>),
}

impl DiscoveryCacheEntry {
    fn addresses(self) -> Vec<String> {
        match self {
            Self::Current { addresses } => addresses,
            Self::Legacy(addresses) => addresses,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncthingEvent {
    pub id: u64,
    #[serde(rename = "type")]
    pub event_type: String,
    pub time: String,
    #[serde(default)]
    pub data: Value,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderView {
    pub id: String,
    pub label: String,
    pub path: String,
    pub folder_type: String,
    pub paused: bool,
    pub device_ids: Vec<String>,
    pub state: String,
    pub state_changed: String,
    pub completion: f64,
    pub global_bytes: u64,
    pub global_files: u64,
    pub need_bytes: u64,
    pub need_items: u64,
    pub pull_errors: u64,
    pub receive_only_changed_bytes: u64,
    pub last_scan: String,
    pub last_file: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub device_id: String,
    pub name: String,
    pub addresses: Vec<String>,
    pub paused: bool,
    pub connected: bool,
    pub address: String,
    pub client_version: String,
    pub connection_type: String,
    pub is_local: bool,
    pub is_self: bool,
    pub completion: f64,
    pub need_bytes: u64,
    pub in_bytes_total: u64,
    pub out_bytes_total: u64,
    pub last_seen: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredDeviceView {
    pub device_id: String,
    pub addresses: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSnapshot {
    pub online: bool,
    pub my_device_id: String,
    pub version: Option<VersionInfo>,
    pub uptime: u64,
    pub folders: Vec<FolderView>,
    pub devices: Vec<DeviceView>,
    pub discovered_devices: Vec<DiscoveredDeviceView>,
    pub total_in_bytes: u64,
    pub total_out_bytes: u64,
    pub overall_completion: f64,
    pub errors: Vec<SystemErrorEntry>,
    pub pending_devices: HashMap<String, PendingDevice>,
    pub pending_folders: HashMap<String, PendingFolder>,
    pub restart_required: bool,
    pub updated_at_unix: u64,
}

impl SyncSnapshot {
    pub fn offline() -> Self {
        Self {
            online: false,
            my_device_id: String::new(),
            version: None,
            uptime: 0,
            folders: Vec::new(),
            devices: Vec::new(),
            discovered_devices: Vec::new(),
            total_in_bytes: 0,
            total_out_bytes: 0,
            overall_completion: 0.0,
            errors: Vec::new(),
            pending_devices: HashMap::new(),
            pending_folders: HashMap::new(),
            restart_required: false,
            updated_at_unix: unix_now(),
        }
    }
}

fn discovery_views(
    discovery: HashMap<String, Vec<String>>,
    my_device_id: &str,
    excluded: &HashSet<String>,
) -> Vec<DiscoveredDeviceView> {
    let mut discovered = discovery
        .into_iter()
        .filter(|(device_id, _)| device_id != my_device_id && !excluded.contains(device_id))
        .map(|(device_id, addresses)| DiscoveredDeviceView {
            device_id,
            addresses,
        })
        .collect::<Vec<_>>();
    discovered.sort_by(|a, b| a.device_id.cmp(&b.device_id));
    discovered
}

pub async fn fetch_transfer_snapshot(client: &SyncthingClient) -> Result<TransferSnapshot> {
    let folders = client.folders().await?;
    let devices = client.devices().await.unwrap_or_default();
    let device_names = devices
        .iter()
        .map(|device| (device.device_id.clone(), device.name.clone()))
        .collect::<HashMap<_, _>>();

    let mut incoming = Vec::new();
    for folder in &folders {
        let Ok(need) = client.folder_need(&folder.id).await else {
            continue;
        };
        let label = if folder.label.is_empty() {
            folder.id.clone()
        } else {
            folder.label.clone()
        };
        for (state, files) in [
            ("downloading", need.progress),
            ("queued", need.queued),
            ("waiting", need.rest),
        ] {
            for file in files {
                incoming.push(TransferItem {
                    folder_id: folder.id.clone(),
                    folder_label: label.clone(),
                    device_id: String::new(),
                    device_name: String::new(),
                    path: file.name,
                    size: Some(file.size),
                    blocks_done: 0,
                    total_blocks: 0,
                    state: state.to_string(),
                    updated_at: file.modified,
                });
            }
        }
    }

    let connections = client.connections().await.unwrap_or_default();
    let events = client.recent_events(240).await.unwrap_or_default();
    let now_unix = unix_now();
    let mut seen_pairs = HashSet::new();
    let mut remote = Vec::new();
    'events: for event in events.iter().rev() {
        if event.event_type != "RemoteDownloadProgress" {
            continue;
        }
        let folder_id = event
            .data
            .get("folder")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let device_id = event
            .data
            .get("device")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if folder_id.is_empty() || device_id.is_empty() {
            continue;
        }
        let connected = connections
            .connections
            .get(device_id)
            .map(|connection| connection.connected)
            .unwrap_or(false);
        let fresh = rfc3339_unix(&event.time)
            .map(|event_unix| now_unix.saturating_sub(event_unix) <= 15)
            .unwrap_or(false);
        if !connected || !fresh {
            continue;
        }
        if !seen_pairs.insert((folder_id.to_string(), device_id.to_string())) {
            continue;
        }
        let Some(state) = event.data.get("state").and_then(Value::as_object) else {
            continue;
        };
        let folder_label = folders
            .iter()
            .find(|folder| folder.id == folder_id)
            .map(|folder| {
                if folder.label.is_empty() {
                    folder.id.clone()
                } else {
                    folder.label.clone()
                }
            })
            .unwrap_or_else(|| folder_id.to_string());
        let device_name = device_names
            .get(device_id)
            .filter(|name| !name.is_empty())
            .cloned()
            .unwrap_or_else(|| device_id.chars().take(7).collect());
        for (path, blocks) in state {
            if remote.len() >= 32 {
                break 'events;
            }
            let blocks_done = blocks.as_u64().unwrap_or_default().min(u32::MAX as u64) as u32;
            let mut size = None;
            let mut total_blocks = 0;
            if let Ok(info) = client.file_info(folder_id, path).await {
                if let Some(global) = info.global {
                    size = Some(global.size);
                    total_blocks = global.num_blocks;
                }
            }
            remote.push(TransferItem {
                folder_id: folder_id.to_string(),
                folder_label: folder_label.clone(),
                device_id: device_id.to_string(),
                device_name: device_name.clone(),
                path: path.clone(),
                size,
                blocks_done,
                total_blocks,
                state: "remote download".to_string(),
                updated_at: event.time.clone(),
            });
        }
    }

    Ok(TransferSnapshot {
        incoming,
        remote,
        updated_at_unix: unix_now(),
    })
}

pub async fn fetch_snapshot(client: &SyncthingClient) -> Result<SyncSnapshot> {
    let status = client.system_status().await?;
    let version = client.version().await.ok();
    let connections = client.connections().await?;
    let folder_config = client.folders().await.unwrap_or_default();
    let device_config = client.devices().await.unwrap_or_default();
    let folder_stats = client.folder_stats().await.unwrap_or_default();
    let device_stats = client.device_stats().await.unwrap_or_default();
    let errors = client.system_errors().await.unwrap_or_default();
    let mut pending_devices = client.pending_devices().await.unwrap_or_default();
    pending_devices.retain(|device_id, _| device_id != &status.my_id);
    let pending_folders = client.pending_folders().await.unwrap_or_default();
    let restart_required = client.restart_required().await.unwrap_or(false);
    let overall = client.completion(None, None).await.unwrap_or_default();
    let discovery = client.discovery().await.unwrap_or_default();
    let mut discovery_excluded = device_config
        .iter()
        .map(|device| device.device_id.clone())
        .collect::<HashSet<_>>();
    discovery_excluded.extend(pending_devices.keys().cloned());
    let discovered_devices = discovery_views(discovery, &status.my_id, &discovery_excluded);

    let mut folders = Vec::new();
    for folder in folder_config {
        let state = client.folder_status(&folder.id).await.unwrap_or_default();
        let completion = client
            .completion(Some(&folder.id), None)
            .await
            .unwrap_or_default();
        let stats = folder_stats.get(&folder.id).cloned().unwrap_or_default();
        folders.push(FolderView {
            id: folder.id.clone(),
            label: if folder.label.is_empty() {
                folder.id.clone()
            } else {
                folder.label
            },
            path: folder.path,
            folder_type: folder.folder_type,
            paused: folder.paused,
            device_ids: folder
                .devices
                .into_iter()
                .map(|device| device.device_id)
                .collect(),
            state: state.state,
            state_changed: state.state_changed,
            completion: completion.completion,
            global_bytes: state.global_bytes,
            global_files: state.global_files,
            need_bytes: state.need_bytes,
            need_items: state.need_total_items,
            pull_errors: state.pull_errors,
            receive_only_changed_bytes: state.receive_only_changed_bytes,
            last_scan: stats.last_scan,
            last_file: stats
                .last_file
                .map(|file| file.filename)
                .unwrap_or_default(),
        });
    }

    let mut devices = Vec::new();
    for device in device_config {
        if device.device_id == status.my_id {
            continue;
        }
        let connection = connections
            .connections
            .get(&device.device_id)
            .cloned()
            .unwrap_or_default();
        let completion = client
            .completion(None, Some(&device.device_id))
            .await
            .unwrap_or_default();
        let stats = device_stats
            .get(&device.device_id)
            .cloned()
            .unwrap_or_default();
        let is_self = device.device_id == status.my_id;
        devices.push(DeviceView {
            device_id: device.device_id,
            name: device.name,
            addresses: device.addresses,
            paused: device.paused,
            connected: connection.connected,
            address: connection.address,
            client_version: connection.client_version,
            connection_type: connection.connection_type,
            is_local: connection.is_local,
            is_self,
            completion: completion.completion,
            need_bytes: completion.need_bytes,
            in_bytes_total: connection.in_bytes_total,
            out_bytes_total: connection.out_bytes_total,
            last_seen: stats.last_seen,
        });
    }

    Ok(SyncSnapshot {
        online: true,
        my_device_id: status.my_id,
        version,
        uptime: status.uptime,
        folders,
        devices,
        discovered_devices,
        total_in_bytes: connections.total.in_bytes_total,
        total_out_bytes: connections.total.out_bytes_total,
        overall_completion: overall.completion,
        errors,
        pending_devices,
        pending_folders,
        restart_required,
        updated_at_unix: unix_now(),
    })
}

pub fn event_summary(event: &SyncthingEvent) -> String {
    let data = &event.data;
    let pick = |key: &str| data.get(key).and_then(Value::as_str).unwrap_or_default();
    match event.event_type.as_str() {
        "ItemFinished" => {
            let item = pick("item");
            let folder = pick("folder");
            if item.is_empty() {
                format!("Finished syncing in {folder}")
            } else {
                format!("Synced {item}")
            }
        }
        "StateChanged" => format!("Folder {} is {}", pick("folder"), pick("to")),
        "DeviceConnected" => format!("Device {} connected", pick("device")),
        "DeviceDisconnected" => format!("Device {} disconnected", pick("device")),
        "FolderSummary" => format!("Folder {} summarized", pick("folder")),
        "FolderErrors" => format!("Folder {} reported sync errors", pick("folder")),
        "ConfigSaved" => "Configuration saved".into(),
        "StartupComplete" => "Syncthing startup complete".into(),
        _ => event.event_type.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_have_a_longer_deadline_and_bound_the_query_size() {
        let client = SyncthingClient::new(18384, "fixture").unwrap();
        let paths = ["a & b/猫".into(), "A & B/猫".into()];
        let request = client
            .scan_request(Some("photos"), &paths)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(request.method(), Method::POST);
        assert_eq!(request.timeout(), Some(&Duration::from_secs(600)));
        assert_eq!(
            request.url().query(),
            Some("folder=photos&sub=a%20%26%20b%2F%E7%8C%AB&sub=A%20%26%20B%2F%E7%8C%AB")
        );
        assert!(client.scan_request(None, &paths).is_err());
        assert!(client
            .scan_request(Some("photos&sub=oops"), &paths)
            .is_err());
        let large = vec!["a".repeat(150); 500];
        let fallback = client
            .scan_request(Some("photos"), &large)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(fallback.url().query(), Some("folder=photos"));
        let all = client.scan_request(None, &[]).unwrap().build().unwrap();
        assert_eq!(all.url().as_str(), "http://127.0.0.1:18384/rest/db/scan");
    }

    #[tokio::test]
    async fn delayed_scan_preserves_syncthing_errors_past_the_normal_deadline() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut client =
            SyncthingClient::new(listener.local_addr().unwrap().port(), "fixture").unwrap();
        client.client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_millis(20))
            .build()
            .unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0; 1024];
            assert!(socket.read(&mut buf).await.unwrap() > 0);
            tokio::time::sleep(Duration::from_millis(100)).await;
            socket.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 13\r\n\r\nfolder paused").await.unwrap();
        });
        let error = client.scan(Some("photos")).await.unwrap_err();
        assert!(error.message.contains("folder paused"), "{error}");
        server.await.unwrap();
    }

    #[test]
    fn validates_folder_ids() {
        assert!(validate_folder_id("photos-2026").is_ok());
        assert!(validate_folder_id("Photos").is_err());
        assert!(validate_folder_id("../x").is_err());
    }

    #[test]
    fn validates_device_id_shape() {
        let id = "P56IOI7-MZJNU2Y-IQGDREY-DM2MGTI-MGL3BXN-PQ6W5BM-TBBZ4TJ-XZWICQ2";
        assert_eq!(normalize_device_id(&id.to_lowercase()).unwrap(), id);
        assert!(validate_device_id("not-a-device").is_err());
    }

    #[test]
    fn decodes_connection_response_shape() {
        let value: ConnectionsResponse = serde_json::from_str(r#"{"connections":{"DEVICE":{"connected":true,"inBytesTotal":5,"outBytesTotal":7}},"total":{"inBytesTotal":5,"outBytesTotal":7}}"#).unwrap();
        assert!(value.connections["DEVICE"].connected);
        assert_eq!(value.total.out_bytes_total, 7);
    }

    #[test]
    fn decodes_current_and_legacy_discovery_entries() {
        let current: HashMap<String, DiscoveryCacheEntry> =
            serde_json::from_str(r#"{"DEVICE":{"addresses":["192.168.1.20:22000"]}}"#).unwrap();
        assert_eq!(
            current.into_iter().next().unwrap().1.addresses(),
            vec!["192.168.1.20:22000"]
        );
        let legacy: HashMap<String, DiscoveryCacheEntry> =
            serde_json::from_str(r#"{"DEVICE":["192.168.1.20:22000"]}"#).unwrap();
        assert_eq!(
            legacy.into_iter().next().unwrap().1.addresses(),
            vec!["192.168.1.20:22000"]
        );
    }

    #[test]
    fn discovery_view_filters_self_configured_and_pending_devices() {
        let mut discovery = HashMap::new();
        discovery.insert("SELF".to_string(), vec!["10.0.0.1:22000".to_string()]);
        discovery.insert("CONFIGURED".to_string(), vec!["10.0.0.2:22000".to_string()]);
        discovery.insert("PENDING".to_string(), vec!["10.0.0.3:22000".to_string()]);
        discovery.insert("NEW".to_string(), vec!["10.0.0.4:22000".to_string()]);
        let excluded = HashSet::from(["CONFIGURED".to_string(), "PENDING".to_string()]);

        let views = discovery_views(discovery, "SELF", &excluded);
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].device_id, "NEW");
        assert_eq!(views[0].addresses, vec!["10.0.0.4:22000"]);
    }

    #[test]
    fn query_encoding_and_browse_prefixes_are_safe() {
        assert_eq!(query_encode("a folder/x y"), "a%20folder%2Fx%20y");
        assert!(validate_browse_prefix("").is_ok());
        assert!(validate_browse_prefix("photos/2026").is_ok());
        assert!(validate_browse_prefix("../photos").is_err());
        assert!(validate_browse_prefix("/photos").is_err());
        assert!(validate_browse_prefix(r"photos\\2026").is_err());
    }

    #[test]
    fn decodes_folder_browse_need_and_error_shapes() {
        let browse: Vec<FolderBrowseEntry> = serde_json::from_str(
            r#"[{"name":"DCIM","type":"FILE_INFO_TYPE_DIRECTORY","size":128,"modTime":"2026-01-01T00:00:00Z"}]"#,
        )
        .unwrap();
        assert_eq!(browse[0].entry_type, "FILE_INFO_TYPE_DIRECTORY");
        let need: FolderNeed = serde_json::from_str(
            r#"{"progress":[{"name":"photo.jpg","size":42,"modified":"2026-01-01T00:00:00Z"}],"queued":[],"rest":[],"page":1,"perpage":32}"#,
        )
        .unwrap();
        assert_eq!(need.progress[0].name, "photo.jpg");
        let errors: FolderErrors = serde_json::from_str(
            r#"{"folder":"photos","errors":[{"path":"noperm.txt","error":"permission denied"}],"page":1,"perpage":40}"#,
        )
        .unwrap();
        assert_eq!(errors.errors[0].path, "noperm.txt");
        let empty_errors: FolderErrors =
            serde_json::from_str(r#"{"folder":"photos","errors":null,"page":1,"perpage":40}"#)
                .unwrap();
        assert!(empty_errors.errors.is_empty());
        let empty_need: FolderNeed = serde_json::from_str(
            r#"{"progress":null,"queued":null,"rest":null,"page":1,"perpage":32}"#,
        )
        .unwrap();
        assert!(empty_need.progress.is_empty());
    }

    #[test]
    fn parses_rfc3339_event_times() {
        assert_eq!(rfc3339_unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(rfc3339_unix("1970-01-01T01:00:00+01:00"), Some(0));
        assert_eq!(rfc3339_unix("1969-12-31T23:30:00-00:30"), Some(0));
        assert_eq!(
            rfc3339_unix("2026-12-02T17:03:18.1117561+01:00"),
            Some(1_796_227_398)
        );
    }
}
