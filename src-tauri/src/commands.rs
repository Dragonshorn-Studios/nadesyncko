use serde::Serialize;
use tauri::State;

use crate::casefix::{CaseConflictGroup, CaseResolution};
use crate::daemon::{ActivityItem, DaemonStatus, LogLine};
use crate::error::Error;
use crate::release::EngineStatus;
use crate::settings::Settings;
use crate::syncthing::{
    FolderBrowseEntry, FolderErrors, FolderNeed, NewDevice, NewFolder, SyncSnapshot,
    SyncthingEvent, TransferSnapshot,
};
use crate::AppState;

type CommandResult<T> = Result<T, String>;

fn command_error(error: Error) -> String {
    error.message
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub settings: Settings,
    pub engine: EngineStatus,
    pub daemon: DaemonStatus,
    pub sync: SyncSnapshot,
    pub activity: Vec<ActivityItem>,
    pub logs: Vec<LogLine>,
}

#[tauri::command]
pub async fn get_bootstrap(state: State<'_, AppState>) -> CommandResult<Bootstrap> {
    let settings = state.settings.get();
    let engine = state.release.status(&settings).await;
    Ok(Bootstrap {
        settings,
        engine,
        daemon: state.daemon.status(),
        sync: state.daemon.sync_snapshot(),
        activity: state.daemon.activity(180),
        logs: state.daemon.logs(180),
    })
}

#[tauri::command]
pub async fn save_settings(
    settings: Settings,
    state: State<'_, AppState>,
) -> CommandResult<Settings> {
    state.settings.update(settings).map_err(command_error)
}

#[tauri::command]
pub async fn engine_check_updates(state: State<'_, AppState>) -> CommandResult<Option<String>> {
    state
        .release
        .check_updates(&state.settings.get())
        .await
        .map_err(command_error)
}

#[tauri::command]
pub async fn engine_install(state: State<'_, AppState>) -> CommandResult<String> {
    state.release.install_latest().await.map_err(command_error)
}

#[tauri::command]
pub async fn engine_status(state: State<'_, AppState>) -> CommandResult<EngineStatus> {
    Ok(state.release.status(&state.settings.get()).await)
}

#[tauri::command]
pub async fn daemon_start(state: State<'_, AppState>) -> CommandResult<DaemonStatus> {
    state.daemon.start().await.map_err(command_error)
}

#[tauri::command]
pub async fn daemon_stop(state: State<'_, AppState>) -> CommandResult<DaemonStatus> {
    state.daemon.stop().await.map_err(command_error)
}

#[tauri::command]
pub async fn daemon_restart(state: State<'_, AppState>) -> CommandResult<DaemonStatus> {
    state.daemon.restart().await.map_err(command_error)
}

#[tauri::command]
pub async fn sync_refresh(state: State<'_, AppState>) -> CommandResult<SyncSnapshot> {
    state.daemon.refresh_sync().await.map_err(command_error)
}

#[tauri::command]
pub async fn scan_folder(
    folder_id: Option<String>,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let client = state.daemon.client().map_err(command_error)?;
    client
        .scan(folder_id.as_deref())
        .await
        .map_err(command_error)?;
    let _ = state.daemon.refresh_sync().await;
    Ok(())
}

#[tauri::command]
pub async fn pause_all(state: State<'_, AppState>) -> CommandResult<()> {
    let client = state.daemon.client().map_err(command_error)?;
    client.pause_device(None).await.map_err(command_error)?;
    let _ = state.daemon.refresh_sync().await;
    Ok(())
}

#[tauri::command]
pub async fn resume_all(state: State<'_, AppState>) -> CommandResult<()> {
    let client = state.daemon.client().map_err(command_error)?;
    client.resume_device(None).await.map_err(command_error)?;
    let _ = state.daemon.refresh_sync().await;
    Ok(())
}

#[tauri::command]
pub async fn add_folder(input: NewFolder, state: State<'_, AppState>) -> CommandResult<()> {
    let client = state.daemon.client().map_err(command_error)?;
    client.add_folder(input).await.map_err(command_error)?;
    let _ = state.daemon.refresh_sync().await;
    Ok(())
}

#[tauri::command]
pub async fn folder_browse(
    folder_id: String,
    prefix: Option<String>,
    state: State<'_, AppState>,
) -> CommandResult<Vec<FolderBrowseEntry>> {
    let client = state.daemon.client().map_err(command_error)?;
    client
        .browse_folder(&folder_id, prefix.as_deref().unwrap_or(""))
        .await
        .map_err(command_error)
}

#[tauri::command]
pub async fn folder_need(
    folder_id: String,
    state: State<'_, AppState>,
) -> CommandResult<FolderNeed> {
    let client = state.daemon.client().map_err(command_error)?;
    client.folder_need(&folder_id).await.map_err(command_error)
}

#[tauri::command]
pub async fn folder_errors(
    folder_id: String,
    state: State<'_, AppState>,
) -> CommandResult<FolderErrors> {
    let client = state.daemon.client().map_err(command_error)?;
    client
        .folder_errors(&folder_id)
        .await
        .map_err(command_error)
}

#[tauri::command]
pub async fn folder_events(
    folder_id: String,
    state: State<'_, AppState>,
) -> CommandResult<Vec<SyncthingEvent>> {
    let client = state.daemon.client().map_err(command_error)?;
    let events = client.recent_events(240).await.map_err(command_error)?;
    Ok(events
        .into_iter()
        .filter(|event| {
            event.data.get("folder").and_then(serde_json::Value::as_str) == Some(folder_id.as_str())
        })
        .collect())
}

#[tauri::command]
pub async fn transfers_snapshot(state: State<'_, AppState>) -> CommandResult<TransferSnapshot> {
    let client = state.daemon.client().map_err(command_error)?;
    crate::syncthing::fetch_transfer_snapshot(&client)
        .await
        .map_err(command_error)
}

#[tauri::command]
pub async fn case_conflicts(
    folder_id: String,
    state: State<'_, AppState>,
) -> CommandResult<Vec<CaseConflictGroup>> {
    let client = state.daemon.client().map_err(command_error)?;
    crate::casefix::conflicts_for_folder(&client, &folder_id)
        .await
        .map_err(command_error)
}

#[tauri::command]
pub async fn resolve_case_conflict(
    folder_id: String,
    remote_path: String,
    local_path: String,
    state: State<'_, AppState>,
) -> CommandResult<CaseResolution> {
    let client = state.daemon.client().map_err(command_error)?;
    let result =
        crate::casefix::resolve_case_conflict(&client, &folder_id, &remote_path, &local_path)
            .await
            .map_err(command_error)?;
    let _ = state.daemon.refresh_sync().await;
    Ok(result)
}

#[tauri::command]
pub async fn set_folder_paused(
    folder_id: String,
    paused: bool,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let client = state.daemon.client().map_err(command_error)?;
    client
        .set_folder_paused(&folder_id, paused)
        .await
        .map_err(command_error)?;
    let _ = state.daemon.refresh_sync().await;
    Ok(())
}

#[tauri::command]
pub async fn remove_folder(folder_id: String, state: State<'_, AppState>) -> CommandResult<()> {
    let client = state.daemon.client().map_err(command_error)?;
    client
        .remove_folder(&folder_id)
        .await
        .map_err(command_error)?;
    let _ = state.daemon.refresh_sync().await;
    Ok(())
}

#[tauri::command]
pub async fn share_folder(
    folder_id: String,
    device_id: String,
    share: bool,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let client = state.daemon.client().map_err(command_error)?;
    client
        .share_folder(&folder_id, &device_id, share)
        .await
        .map_err(command_error)?;
    let _ = state.daemon.refresh_sync().await;
    Ok(())
}

#[tauri::command]
pub async fn add_device(input: NewDevice, state: State<'_, AppState>) -> CommandResult<()> {
    let client = state.daemon.client().map_err(command_error)?;
    client.add_device(input).await.map_err(command_error)?;
    let _ = state.daemon.refresh_sync().await;
    Ok(())
}

#[tauri::command]
pub async fn accept_pending_device(
    device_id: String,
    name: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    add_device(NewDevice { device_id, name }, state).await
}

#[tauri::command]
pub async fn set_device_paused(
    device_id: String,
    paused: bool,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let client = state.daemon.client().map_err(command_error)?;
    client
        .set_device_paused(&device_id, paused)
        .await
        .map_err(command_error)?;
    let _ = state.daemon.refresh_sync().await;
    Ok(())
}

#[tauri::command]
pub async fn remove_device(device_id: String, state: State<'_, AppState>) -> CommandResult<()> {
    let client = state.daemon.client().map_err(command_error)?;
    client
        .remove_device(&device_id)
        .await
        .map_err(command_error)?;
    let _ = state.daemon.refresh_sync().await;
    Ok(())
}

#[tauri::command]
pub async fn pause_device(
    device_id: Option<String>,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let client = state.daemon.client().map_err(command_error)?;
    client
        .pause_device(device_id.as_deref())
        .await
        .map_err(command_error)?;
    let _ = state.daemon.refresh_sync().await;
    Ok(())
}

#[tauri::command]
pub async fn resume_device(
    device_id: Option<String>,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let client = state.daemon.client().map_err(command_error)?;
    client
        .resume_device(device_id.as_deref())
        .await
        .map_err(command_error)?;
    let _ = state.daemon.refresh_sync().await;
    Ok(())
}

#[tauri::command]
pub fn open_native_gui(state: State<'_, AppState>) -> CommandResult<()> {
    let url = state.daemon.api_url();
    open::that_detached(&url).map_err(|error| format!("Could not open the Syncthing GUI: {error}"))
}
