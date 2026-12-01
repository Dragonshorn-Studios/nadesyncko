use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;
use tauri_plugin_updater::UpdaterExt;

pub const PROGRESS_EVENT: &str = "nadesyncko://update-progress";
const PROGRESS_INTERVAL: Duration = Duration::from_millis(120);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub date: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub received: u64,
    pub total: Option<u64>,
}

fn update_failed(error: tauri_plugin_updater::Error) -> String {
    format!("Could not update Nadesyncko: {error}")
}

fn last_progress(progress: &Mutex<DownloadProgress>) -> DownloadProgress {
    *progress
        .lock()
        .expect("the progress is only ever held for a copy or an assignment")
}

fn completed(seen: DownloadProgress) -> DownloadProgress {
    let size = seen.total.unwrap_or(seen.received);
    DownloadProgress {
        received: size,
        total: Some(size),
    }
}

#[derive(Debug)]
struct Throttle {
    interval: Duration,
    last_sent: Option<Instant>,
}

impl Throttle {
    fn new(interval: Duration) -> Self {
        Self {
            interval,
            last_sent: None,
        }
    }

    fn admit(&mut self, now: Instant) -> bool {
        match self.last_sent {
            Some(last) if now.duration_since(last) < self.interval => false,
            _ => {
                self.last_sent = Some(now);
                true
            }
        }
    }
}

fn advance(seen: &mut DownloadProgress, chunk: usize, total: Option<u64>) {
    seen.received += chunk as u64;
    if total.is_some() {
        seen.total = total;
    }
}

fn step(
    seen: &Mutex<DownloadProgress>,
    throttle: &mut Throttle,
    chunk: usize,
    total: Option<u64>,
    now: Instant,
) -> Option<DownloadProgress> {
    let current = {
        let mut seen = seen
            .lock()
            .expect("the progress is only ever held for a copy or an assignment");
        advance(&mut seen, chunk, total);
        *seen
    };
    throttle.admit(now).then_some(current)
}

struct Installing;

static INSTALLING: AtomicBool = AtomicBool::new(false);

impl Installing {
    fn enter() -> Result<Self, String> {
        if INSTALLING.swap(true, Ordering::SeqCst) {
            return Err("An update is already being downloaded and installed.".into());
        }
        Ok(Self)
    }
}

impl Drop for Installing {
    fn drop(&mut self) {
        INSTALLING.store(false, Ordering::SeqCst);
    }
}

async fn newest(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Update>, String> {
    app.updater_builder()
        .build()
        .map_err(update_failed)?
        .check()
        .await
        .map_err(update_failed)
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    Ok(newest(&app).await?.map(|update| UpdateInfo {
        version: update.version,
        date: update.date.map(|date| date.to_string()),
        notes: update.body,
    }))
}

#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let _installing = Installing::enter()?;
    let update = newest(&app)
        .await?
        .ok_or_else(|| "There is no newer release to install.".to_string())?;

    let progress = Arc::new(Mutex::new(DownloadProgress {
        received: 0,
        total: None,
    }));
    let seen = Arc::clone(&progress);
    let emitter = app.clone();
    let finished_emitter = app.clone();
    let mut throttle = Throttle::new(PROGRESS_INTERVAL);

    let bytes = update
        .download(
            move |chunk, total| {
                if let Some(current) = step(&seen, &mut throttle, chunk, total, Instant::now()) {
                    let _ = emitter.emit(PROGRESS_EVENT, current);
                }
            },
            move || {
                let _ = finished_emitter.emit(PROGRESS_EVENT, completed(last_progress(&progress)));
            },
        )
        .await
        .map_err(update_failed)?;

    // The Windows updater exits this process after starting the installer. Stop
    // the child daemon while a controlled shutdown is still possible; otherwise
    // updating the shell could orphan a running Syncthing process.
    let daemon = app.state::<AppState>().daemon.clone();
    let stopped = tokio::time::timeout(Duration::from_secs(8), daemon.stop()).await;
    match stopped {
        Ok(Ok(_status)) => {}
        Ok(Err(error)) => return Err(format!("The update was downloaded, but Syncthing could not be stopped first: {error}")),
        Err(_) => return Err("The update was downloaded, but Syncthing did not stop within eight seconds. The update was not installed.".into()),
    }

    update.install(bytes).map_err(update_failed)
}
