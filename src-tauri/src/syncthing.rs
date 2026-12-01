use std::collections::HashMap;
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
        let response = request.send().await?;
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
        if let Some(id) = folder {
            validate_folder_id(id)?;
        }
        let path = folder
            .map(|id| format!("db/scan?folder={id}"))
            .unwrap_or_else(|| "db/scan".into());
        self.empty(Method::POST, &path).await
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSnapshot {
    pub online: bool,
    pub my_device_id: String,
    pub version: Option<VersionInfo>,
    pub uptime: u64,
    pub folders: Vec<FolderView>,
    pub devices: Vec<DeviceView>,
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
}
