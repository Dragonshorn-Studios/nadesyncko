use std::collections::VecDeque;
use std::fs;
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use regex::Regex;
use serde::Serialize;
use tokio::process::Child;
use tokio::task::JoinHandle;

use crate::error::{Error, Result};
use crate::paths::AppPaths;
use crate::process::{self, force_kill, KillOnCloseGuard};
use crate::release::ReleaseManager;
use crate::settings::{default_gui_port, ConfigStore, Settings};
use crate::syncthing::{event_summary, fetch_snapshot, unix_now, SyncSnapshot, SyncthingClient};

const MAX_LOG_LINES: usize = 360;
const MAX_ACTIVITY_ITEMS: usize = 280;

pub type DaemonSink = Arc<dyn Fn(DaemonStatus) + Send + Sync>;
pub type SyncSink = Arc<dyn Fn(SyncSnapshot) + Send + Sync>;
pub type ActivitySink = Arc<dyn Fn(ActivityItem) + Send + Sync>;
pub type LogSink = Arc<dyn Fn(LogLine) + Send + Sync>;

#[derive(Clone, Default)]
pub struct DaemonHooks {
    pub daemon: Option<DaemonSink>,
    pub sync: Option<SyncSink>,
    pub activity: Option<ActivitySink>,
    pub log: Option<LogSink>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DaemonPhase {
    MissingBinary,
    Stopped,
    Starting,
    Online,
    Unhealthy,
    Stopping,
    Exited,
}

impl DaemonPhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::MissingBinary => "not installed",
            Self::Stopped => "stopped",
            Self::Starting => "starting",
            Self::Online => "online",
            Self::Unhealthy => "unhealthy",
            Self::Stopping => "stopping",
            Self::Exited => "exited",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DaemonStatus {
    pub phase: DaemonPhase,
    pub pid: Option<u32>,
    pub api_url: Option<String>,
    pub started_at_unix: Option<u64>,
    pub binary_path: Option<String>,
    pub binary_source: Option<String>,
    pub binary_version: Option<String>,
    pub last_error: Option<String>,
}

impl Default for DaemonStatus {
    fn default() -> Self {
        Self {
            phase: DaemonPhase::Stopped,
            pid: None,
            api_url: None,
            started_at_unix: None,
            binary_path: None,
            binary_source: None,
            binary_version: None,
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub stream: String,
    pub line: String,
    pub at_unix: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityItem {
    pub id: u64,
    pub kind: String,
    pub message: String,
    pub at_unix: u64,
}

struct SyncSession {
    client: Arc<SyncthingClient>,
    failed_polls: u8,
}

pub struct DaemonManager {
    paths: AppPaths,
    settings: Arc<ConfigStore>,
    release: Arc<ReleaseManager>,
    status: RwLock<DaemonStatus>,
    sync: RwLock<SyncSnapshot>,
    logs: RwLock<VecDeque<LogLine>>,
    activity: RwLock<VecDeque<ActivityItem>>,
    child: Arc<Mutex<Option<Child>>>,
    child_guard: Arc<Mutex<Option<KillOnCloseGuard>>>,
    session: RwLock<Option<SyncSession>>,
    operation: tokio::sync::Mutex<()>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
    hooks: RwLock<DaemonHooks>,
    stopping: AtomicBool,
    next_activity_id: AtomicU64,
}

impl DaemonManager {
    pub fn new(paths: AppPaths, settings: Arc<ConfigStore>, release: Arc<ReleaseManager>) -> Self {
        let initial = DaemonStatus {
            phase: if release.resolve_binary(&settings.get()).is_some() {
                DaemonPhase::Stopped
            } else {
                DaemonPhase::MissingBinary
            },
            ..DaemonStatus::default()
        };
        Self {
            paths,
            settings,
            release,
            status: RwLock::new(initial),
            sync: RwLock::new(SyncSnapshot::offline()),
            logs: RwLock::new(VecDeque::new()),
            activity: RwLock::new(VecDeque::new()),
            child: Arc::new(Mutex::new(None)),
            child_guard: Arc::new(Mutex::new(None)),
            session: RwLock::new(None),
            operation: tokio::sync::Mutex::new(()),
            tasks: Mutex::new(Vec::new()),
            hooks: RwLock::new(DaemonHooks::default()),
            stopping: AtomicBool::new(false),
            next_activity_id: AtomicU64::new(1),
        }
    }

    pub fn set_hooks(&self, hooks: DaemonHooks) {
        *self.hooks.write().expect("daemon hooks lock") = hooks;
    }

    pub fn status(&self) -> DaemonStatus {
        self.status.read().expect("daemon status lock").clone()
    }

    pub fn sync_snapshot(&self) -> SyncSnapshot {
        self.sync.read().expect("sync snapshot lock").clone()
    }

    pub fn logs(&self, limit: usize) -> Vec<LogLine> {
        let logs = self.logs.read().expect("logs lock");
        logs.iter().rev().take(limit).rev().cloned().collect()
    }

    pub fn activity(&self, limit: usize) -> Vec<ActivityItem> {
        let activity = self.activity.read().expect("activity lock");
        activity.iter().rev().take(limit).rev().cloned().collect()
    }

    pub fn api_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.settings.get().gui_port)
    }

    fn hooks(&self) -> DaemonHooks {
        self.hooks.read().expect("daemon hooks lock").clone()
    }

    fn set_status(&self, update: impl FnOnce(&mut DaemonStatus)) {
        let snapshot = {
            let mut status = self.status.write().expect("daemon status lock");
            update(&mut status);
            status.clone()
        };
        if let Some(sink) = self.hooks().daemon {
            sink(snapshot);
        }
    }

    fn set_sync(&self, snapshot: SyncSnapshot) {
        {
            *self.sync.write().expect("sync snapshot lock") = snapshot.clone();
        }
        if let Some(sink) = self.hooks().sync {
            sink(snapshot);
        }
    }

    fn record_activity(&self, kind: &str, message: impl Into<String>) {
        let item = ActivityItem {
            id: self.next_activity_id.fetch_add(1, Ordering::Relaxed),
            kind: kind.to_string(),
            message: message.into(),
            at_unix: unix_now(),
        };
        {
            let mut activity = self.activity.write().expect("activity lock");
            activity.push_back(item.clone());
            while activity.len() > MAX_ACTIVITY_ITEMS {
                activity.pop_front();
            }
        }
        if let Some(sink) = self.hooks().activity {
            sink(item);
        }
    }

    fn append_log(&self, stream: &str, line: impl Into<String>) {
        let line = line.into();
        if line.trim().is_empty() {
            return;
        }
        let item = LogLine {
            stream: stream.to_string(),
            line,
            at_unix: unix_now(),
        };
        {
            let mut logs = self.logs.write().expect("logs lock");
            logs.push_back(item.clone());
            while logs.len() > MAX_LOG_LINES {
                logs.pop_front();
            }
        }
        if let Some(sink) = self.hooks().log {
            sink(item);
        }
    }

    fn has_child(&self) -> bool {
        self.child.lock().expect("child lock").is_some()
    }

    fn abort_tasks(&self) {
        let mut tasks = self.tasks.lock().expect("task lock");
        for task in tasks.drain(..) {
            task.abort();
        }
    }

    fn push_task(&self, task: JoinHandle<()>) {
        self.tasks.lock().expect("task lock").push(task);
    }

    async fn ensure_generated_config(&self, binary: &Path) -> Result<()> {
        self.paths.ensure_dirs()?;
        if self.paths.syncthing_config_file().is_file() {
            return Ok(());
        }
        let mut command = process::base_command(binary);
        command
            .arg("generate")
            .arg("--config")
            .arg(self.paths.syncthing_config_dir())
            .arg("--data")
            .arg(self.paths.syncthing_data_dir())
            .arg("--no-port-probing");
        process::capture(
            command,
            Duration::from_secs(45),
            "Preparing the private Syncthing configuration",
        )
        .await?;
        if !self.paths.syncthing_config_file().is_file() {
            return Err(Error::internal(
                "Syncthing finished setup without writing config.xml.",
            ));
        }
        Ok(())
    }

    fn read_api_key(&self) -> Result<String> {
        let text = fs::read_to_string(self.paths.syncthing_config_file())?;
        let key = Regex::new(r"<apikey>\s*([^<\s]+)\s*</apikey>")
            .expect("valid regex")
            .captures(&text)
            .and_then(|captures| captures.get(1))
            .map(|found| found.as_str().to_string());
        key.ok_or_else(|| Error::internal("Syncthing's config.xml does not contain an API key."))
    }

    fn port_available(port: u16) -> bool {
        TcpListener::bind(("127.0.0.1", port)).is_ok()
    }

    fn find_available_port(start: u16) -> Option<u16> {
        (0..100)
            .filter_map(|offset| start.checked_add(offset))
            .find(|port| Self::port_available(*port))
    }

    fn check_port(&self, port: u16) -> Result<()> {
        if Self::port_available(port) {
            return Ok(());
        }
        Err(Error::unavailable(format!(
            "Port {port} is already in use. Another Syncthing instance or application may be using it; choose another GUI port in Settings."
        )))
    }

    fn prepare_settings(&self) -> Result<Settings> {
        let mut settings = self.settings.get();
        let default_port = default_gui_port();
        if settings.gui_port == default_port && !Self::port_available(settings.gui_port) {
            if let Some(port) = Self::find_available_port(default_port.saturating_add(1)) {
                settings.gui_port = port;
                let saved = self.settings.update(settings.clone())?;
                self.record_activity(
                    "process",
                    format!("Port {default_port} is occupied; using loopback port {port} instead"),
                );
                return Ok(saved);
            }
        }
        Ok(settings)
    }

    fn spawn_process(&self, binary: &Path, settings: &Settings) -> Result<Child> {
        let mut command = process::suspended_base_command(binary);
        command
            .arg("serve")
            .arg("--config")
            .arg(self.paths.syncthing_config_dir())
            .arg("--data")
            .arg(self.paths.syncthing_data_dir())
            .arg("--gui-address")
            .arg(format!("http://127.0.0.1:{}", settings.gui_port))
            .arg("--no-browser")
            .arg("--no-upgrade")
            .arg("--no-restart")
            .arg("--no-console")
            .arg("--no-port-probing");
        if settings.start_paused {
            command.arg("--paused");
        }
        command
            .spawn()
            .map_err(|err| Error::unavailable(format!("Could not start Syncthing ({err}).")))
    }

    fn spawn_pipe_reader(
        self: &Arc<Self>,
        stream: &'static str,
        pipe: impl tokio::io::AsyncRead + Unpin + Send + 'static,
    ) {
        let manager = Arc::clone(self);
        tokio::spawn(async move {
            use tokio::io::{AsyncBufReadExt, BufReader};
            let mut lines = BufReader::new(pipe).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                manager.append_log(stream, line.chars().take(900).collect::<String>());
            }
        });
    }

    fn spawn_monitor(self: &Arc<Self>) {
        let manager = Arc::clone(self);
        let child_slot = Arc::clone(&self.child);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(180)).await;
                let exit = {
                    let mut slot = child_slot.lock().expect("child lock");
                    match slot.as_mut() {
                        Some(child) => match child.try_wait() {
                            Ok(Some(status)) => {
                                *slot = None;
                                Some((status.success(), status.to_string()))
                            }
                            Ok(None) => None,
                            Err(_) => {
                                *slot = None;
                                Some((false, "unknown exit status".to_string()))
                            }
                        },
                        None => return,
                    }
                };
                if let Some((success, status_text)) = exit {
                    manager.session.write().expect("session lock").take();
                    manager.child_guard.lock().expect("child guard lock").take();
                    let intentional = manager.stopping.load(Ordering::SeqCst);
                    if intentional {
                        manager.set_status(|state| {
                            state.phase = DaemonPhase::Stopped;
                            state.pid = None;
                            state.started_at_unix = None;
                            state.api_url = None;
                        });
                        manager.record_activity("process", "Syncthing stopped");
                    } else {
                        let message = if success {
                            "Syncthing exited".to_string()
                        } else {
                            format!("Syncthing exited unexpectedly ({status_text})")
                        };
                        manager.set_status(|state| {
                            state.phase = DaemonPhase::Exited;
                            state.pid = None;
                            state.started_at_unix = None;
                            state.api_url = None;
                            state.last_error = if success { None } else { Some(message.clone()) };
                        });
                        manager.record_activity("error", message);
                        manager.set_sync(SyncSnapshot::offline());
                    }
                    return;
                }
            }
        });
    }

    fn apply_snapshot(&self, client: &Arc<SyncthingClient>, result: Result<SyncSnapshot>) {
        const FAILURE_THRESHOLD: u8 = 3;
        let (changed, snapshot) = {
            let mut active = self.session.write().expect("session lock");
            // Discard requests that finished after a stop or restart.
            let Some(session) = active.as_mut().filter(|s| Arc::ptr_eq(&s.client, client)) else {
                return;
            };
            let mut status = self.status.write().expect("daemon status lock");
            if !matches!(status.phase, DaemonPhase::Online | DaemonPhase::Unhealthy) {
                return;
            }
            let previous = status.phase;
            let snapshot = match result {
                Ok(snapshot) => {
                    session.failed_polls = 0;
                    status.phase = DaemonPhase::Online;
                    status.last_error = None;
                    snapshot
                }
                Err(error) => {
                    session.failed_polls = session.failed_polls.saturating_add(1);
                    if session.failed_polls != FAILURE_THRESHOLD {
                        return;
                    }
                    status.phase = DaemonPhase::Unhealthy;
                    status.last_error = Some(error.message);
                    SyncSnapshot::offline()
                }
            };
            *self.sync.write().expect("sync snapshot lock") = snapshot.clone();
            ((previous != status.phase).then(|| status.clone()), snapshot)
        };
        let hooks = self.hooks();
        if let (Some(status), Some(sink)) = (changed, hooks.daemon) {
            sink(status);
        }
        if let Some(sink) = hooks.sync {
            sink(snapshot);
        }
    }

    fn spawn_background_tasks(self: &Arc<Self>, client: SyncthingClient) {
        let client = Arc::new(client);
        *self.session.write().expect("session lock") = Some(SyncSession {
            client: client.clone(),
            failed_polls: 0,
        });

        let poll_manager = Arc::clone(self);
        let poll_client = client.clone();
        self.push_task(tokio::spawn(async move {
            loop {
                let result = fetch_snapshot(&poll_client).await;
                poll_manager.apply_snapshot(&poll_client, result);
                tokio::time::sleep(Duration::from_millis(3200)).await;
            }
        }));

        let event_manager = Arc::clone(self);
        let event_client = client;
        self.push_task(tokio::spawn(async move {
            let mut since = event_client.latest_event_id().await.unwrap_or(0);
            loop {
                match event_client.events_since(since).await {
                    Ok(events) => {
                        for event in events {
                            since = since.max(event.id);
                            let kind = if event.event_type.contains("Error") {
                                "error"
                            } else {
                                "event"
                            };
                            event_manager.record_activity(kind, event_summary(&event));
                        }
                    }
                    Err(_) => tokio::time::sleep(Duration::from_millis(1800)).await,
                }
            }
        }));
    }

    async fn wait_until_ready(&self, client: &SyncthingClient) -> Result<()> {
        let deadline = std::time::Instant::now() + Duration::from_secs(24);
        loop {
            if !self.has_child() {
                return Err(Error::unavailable(
                    "Syncthing exited before its REST API became ready.",
                ));
            }
            match client.ping().await {
                Ok(()) => return Ok(()),
                Err(_) if std::time::Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(350)).await
                }
                Err(error) => return Err(error),
            }
        }
    }

    pub async fn start(self: &Arc<Self>) -> Result<DaemonStatus> {
        let _operation = self.operation.lock().await;
        if self.has_child() {
            return Ok(self.status());
        }
        self.abort_tasks();
        self.stopping.store(false, Ordering::SeqCst);

        let settings = self.prepare_settings()?;
        let resolution = self.release.resolve_binary(&settings).ok_or_else(|| {
            Error::engine_missing(
                "Syncthing is not installed. Download it from the setup card or Settings.",
            )
        })?;
        let binary_version = self.release.binary_version(&resolution.path).await;
        self.ensure_generated_config(&resolution.path).await?;
        self.check_port(settings.gui_port)?;
        let api_key = self.read_api_key()?;
        let client = SyncthingClient::new(settings.gui_port, api_key)?;

        self.set_status(|state| {
            state.phase = DaemonPhase::Starting;
            state.last_error = None;
            state.binary_path = Some(resolution.path.to_string_lossy().to_string());
            state.binary_source = Some(resolution.source.into());
            state.binary_version = binary_version;
            state.api_url = None;
        });

        let mut child = self.spawn_process(&resolution.path, &settings)?;
        let child_guard = match process::kill_with_parent(&child) {
            Ok(guard) => Some(guard),
            Err(error) => {
                force_kill(&mut child);
                self.set_status(|state| {
                    state.phase = DaemonPhase::Exited;
                    state.last_error = Some(error.message.clone());
                });
                return Err(error);
            }
        };
        if let Err(error) = process::resume_suspended_child(&child) {
            drop(child_guard);
            force_kill(&mut child);
            self.set_status(|state| {
                state.phase = DaemonPhase::Exited;
                state.last_error = Some(error.message.clone());
            });
            return Err(error);
        }
        let pid = child.id();
        if let Some(stdout) = child.stdout.take() {
            self.spawn_pipe_reader("stdout", stdout);
        }
        if let Some(stderr) = child.stderr.take() {
            self.spawn_pipe_reader("stderr", stderr);
        }
        *self.child_guard.lock().expect("child guard lock") = child_guard;
        *self.child.lock().expect("child lock") = Some(child);
        self.spawn_monitor();
        self.record_activity(
            "process",
            format!("Starting Syncthing on 127.0.0.1:{}", settings.gui_port),
        );
        self.set_status(|state| {
            state.pid = pid;
            state.started_at_unix = Some(unix_now());
        });

        if let Err(error) = self.wait_until_ready(&client).await {
            if let Some(child) = self.child.lock().expect("child lock").as_mut() {
                force_kill(child);
            }
            self.child_guard.lock().expect("child guard lock").take();
            self.set_status(|state| {
                state.phase = DaemonPhase::Exited;
                state.last_error = Some(error.message.clone());
            });
            self.record_activity(
                "error",
                format!("Syncthing did not become ready: {}", error.message),
            );
            return Err(error);
        }

        self.spawn_background_tasks(client.clone());
        self.set_status(|state| {
            state.phase = DaemonPhase::Online;
            state.api_url = Some(client.base_url().to_string());
            state.last_error = None;
        });
        self.record_activity("process", "Syncthing REST API is online");
        Ok(self.status())
    }

    pub async fn stop(self: &Arc<Self>) -> Result<DaemonStatus> {
        let _operation = self.operation.lock().await;
        if !self.has_child() {
            self.set_status(|state| {
                if state.phase != DaemonPhase::MissingBinary {
                    state.phase = DaemonPhase::Stopped;
                }
                state.pid = None;
                state.started_at_unix = None;
                state.api_url = None;
            });
            self.set_sync(SyncSnapshot::offline());
            return Ok(self.status());
        }

        self.stopping.store(true, Ordering::SeqCst);
        self.set_status(|state| state.phase = DaemonPhase::Stopping);
        let client = self.session_client().ok();
        if let Some(client) = client {
            let _ = tokio::time::timeout(Duration::from_millis(2600), client.shutdown()).await;
        }

        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        while self.has_child() && std::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(140)).await;
        }
        if let Some(child) = self.child.lock().expect("child lock").as_mut() {
            force_kill(child);
            self.child_guard.lock().expect("child guard lock").take();
            self.record_activity(
                "process",
                "Syncthing did not stop in time and was terminated",
            );
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
        self.abort_tasks();
        self.session.write().expect("session lock").take();
        self.set_sync(SyncSnapshot::offline());
        self.set_status(|state| {
            state.phase = DaemonPhase::Stopped;
            state.pid = None;
            state.started_at_unix = None;
            state.api_url = None;
        });
        self.stopping.store(false, Ordering::SeqCst);
        Ok(self.status())
    }

    pub async fn restart(self: &Arc<Self>) -> Result<DaemonStatus> {
        self.stop().await?;
        self.start().await
    }

    pub async fn refresh_sync(&self) -> Result<SyncSnapshot> {
        let client = self.session_client()?;
        let snapshot = fetch_snapshot(&client).await?;
        self.apply_snapshot(&client, Ok(snapshot.clone()));
        Ok(snapshot)
    }

    pub fn client(&self) -> Result<SyncthingClient> {
        self.session_client().map(|client| (*client).clone())
    }

    fn session_client(&self) -> Result<Arc<SyncthingClient>> {
        self.session
            .read()
            .expect("session lock")
            .as_ref()
            .map(|session| session.client.clone())
            .ok_or_else(|| Error::unavailable("Syncthing is not online."))
    }
}

impl Drop for DaemonManager {
    fn drop(&mut self) {
        if let Some(child) = self.child.lock().expect("child lock").as_mut() {
            force_kill(child);
        }
        self.child_guard.lock().expect("child guard lock").take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_key_is_read_from_config_xml() {
        let dir = tempfile::TempDir::new().unwrap();
        let paths = AppPaths {
            roaming: dir.path().join("roaming"),
            local: dir.path().join("local"),
        };
        fs::create_dir_all(paths.syncthing_config_dir()).unwrap();
        fs::write(
            paths.syncthing_config_file(),
            "<configuration><gui><apikey>abc123</apikey></gui></configuration>",
        )
        .unwrap();
        let settings = Arc::new(ConfigStore::load(&paths).unwrap());
        let release = Arc::new(ReleaseManager::new(paths.clone()).unwrap());
        let manager = DaemonManager::new(paths, settings, release);
        assert_eq!(manager.read_api_key().unwrap(), "abc123");
    }

    fn online_manager(dir: &tempfile::TempDir) -> (DaemonManager, Arc<SyncthingClient>) {
        let paths = AppPaths {
            roaming: dir.path().join("roaming"),
            local: dir.path().join("local"),
        };
        let settings = Arc::new(ConfigStore::load(&paths).unwrap());
        let release = Arc::new(ReleaseManager::new(paths.clone()).unwrap());
        let manager = DaemonManager::new(paths, settings, release);
        let client = Arc::new(SyncthingClient::new(18384, "fixture").unwrap());
        *manager.session.write().unwrap() = Some(SyncSession {
            client: client.clone(),
            failed_polls: 0,
        });
        manager.set_status(|status| status.phase = DaemonPhase::Online);
        (manager, client)
    }

    #[test]
    fn transient_failures_keep_data_and_recovery_clears_the_warning() {
        let dir = tempfile::tempdir().unwrap();
        let (manager, client) = online_manager(&dir);
        let phases = Arc::new(Mutex::new(Vec::new()));
        let seen = phases.clone();
        manager.set_hooks(DaemonHooks {
            daemon: Some(Arc::new(move |status| {
                seen.lock().unwrap().push(status.phase)
            })),
            ..Default::default()
        });
        let mut snapshot = SyncSnapshot::offline();
        snapshot.online = true;
        snapshot.total_in_bytes = 123;
        for _ in 0..2 {
            manager.apply_snapshot(&client, Ok(snapshot.clone()));
            for _ in 0..2 {
                manager.apply_snapshot(&client, Err(Error::unavailable("timeout")));
                assert_eq!(manager.status().phase, DaemonPhase::Online);
                assert_eq!(manager.sync_snapshot().total_in_bytes, 123);
            }
        }
        manager.apply_snapshot(&client, Err(Error::unavailable("timeout")));
        assert_eq!(manager.status().phase, DaemonPhase::Unhealthy);
        assert_eq!(manager.status().last_error.as_deref(), Some("timeout"));
        assert!(!manager.sync_snapshot().online);
        manager.apply_snapshot(&client, Err(Error::unavailable("timeout")));
        manager.apply_snapshot(&client, Ok(snapshot));
        assert!(manager.status().last_error.is_none());
        assert!(manager.sync_snapshot().online);
        assert_eq!(
            *phases.lock().unwrap(),
            [DaemonPhase::Unhealthy, DaemonPhase::Online]
        );
    }

    #[test]
    fn late_refresh_cannot_revive_a_stopped_or_replaced_session() {
        let dir = tempfile::tempdir().unwrap();
        let (manager, client) = online_manager(&dir);
        let mut snapshot = SyncSnapshot::offline();
        snapshot.online = true;
        for phase in [
            DaemonPhase::Stopping,
            DaemonPhase::Stopped,
            DaemonPhase::Exited,
        ] {
            manager.set_status(|status| status.phase = phase);
            manager.apply_snapshot(&client, Ok(snapshot.clone()));
            assert_eq!(manager.status().phase, phase);
            assert!(!manager.sync_snapshot().online);
        }
        manager.set_status(|status| status.phase = DaemonPhase::Unhealthy);
        let previous = Arc::new((*client).clone());
        manager.apply_snapshot(&previous, Ok(snapshot));
        assert_eq!(manager.status().phase, DaemonPhase::Unhealthy);
        assert!(!manager.sync_snapshot().online);
    }

    #[test]
    fn default_status_is_serializable() {
        let json = serde_json::to_value(DaemonStatus::default()).unwrap();
        assert_eq!(json["phase"], "stopped");
    }

    #[test]
    fn occupied_profile_default_port_moves_to_a_free_loopback_port() {
        let dir = tempfile::TempDir::new().unwrap();
        let paths = AppPaths {
            roaming: dir.path().join("roaming"),
            local: dir.path().join("local"),
        };
        let settings = Arc::new(ConfigStore::load(&paths).unwrap());
        let release = Arc::new(ReleaseManager::new(paths.clone()).unwrap());
        let manager = DaemonManager::new(paths, settings, release);
        let blocker = TcpListener::bind(("127.0.0.1", default_gui_port())).unwrap();

        let prepared = manager.prepare_settings().unwrap();
        assert_ne!(prepared.gui_port, default_gui_port());
        assert!(DaemonManager::port_available(prepared.gui_port));
        drop(blocker);
    }

    #[test]
    fn custom_non_default_port_remains_strict() {
        let dir = tempfile::TempDir::new().unwrap();
        let paths = AppPaths {
            roaming: dir.path().join("roaming"),
            local: dir.path().join("local"),
        };
        let store = Arc::new(ConfigStore::load(&paths).unwrap());
        let blocker = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let occupied = blocker.local_addr().unwrap().port();
        store
            .update(Settings {
                gui_port: occupied,
                ..Settings::default()
            })
            .unwrap();
        let release = Arc::new(ReleaseManager::new(paths.clone()).unwrap());
        let manager = DaemonManager::new(paths, store, release);

        let prepared = manager.prepare_settings().unwrap();
        assert_eq!(prepared.gui_port, occupied);
        assert!(manager.check_port(occupied).is_err());
    }
}
