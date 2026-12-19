pub mod casefix;
mod commands;
pub mod daemon;
pub mod error;
pub mod paths;
pub mod process;
pub mod release;
pub mod settings;
pub mod syncthing;
pub mod updater;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::menu::MenuBuilder;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

use crate::daemon::{ActivitySink, DaemonHooks, DaemonManager, DaemonSink, LogSink, SyncSink};
use crate::paths::AppPaths;
use crate::release::{ProgressSink, ReleaseManager};
use crate::settings::ConfigStore;

pub const DAEMON_EVENT: &str = "nadesyncko://daemon";
pub const SYNC_EVENT: &str = "nadesyncko://sync";
pub const ACTIVITY_EVENT: &str = "nadesyncko://activity";
pub const LOG_EVENT: &str = "nadesyncko://log";
pub const RELEASE_EVENT: &str = "nadesyncko://release";
pub const MAIN_WINDOW: &str = "main";

#[derive(Clone)]
pub struct AppState {
    pub paths: AppPaths,
    pub settings: Arc<ConfigStore>,
    pub release: Arc<ReleaseManager>,
    pub daemon: Arc<DaemonManager>,
}

fn focus_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn spawn_start(app: &AppHandle) {
    let daemon = app.state::<AppState>().daemon.clone();
    tauri::async_runtime::spawn(async move {
        let _ = daemon.start().await;
    });
}

fn spawn_stop(app: &AppHandle) {
    let daemon = app.state::<AppState>().daemon.clone();
    tauri::async_runtime::spawn(async move {
        let _ = daemon.stop().await;
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let paths = AppPaths::detect().expect("Windows did not say where Nadesyncko may keep its data");
    paths
        .ensure_dirs()
        .expect("Nadesyncko could not prepare its data folders");
    let settings =
        Arc::new(ConfigStore::load(&paths).expect("Nadesyncko could not load its settings"));
    let release = Arc::new(
        ReleaseManager::new(paths.clone()).expect("Nadesyncko could not prepare release downloads"),
    );
    let daemon = Arc::new(DaemonManager::new(
        paths.clone(),
        Arc::clone(&settings),
        Arc::clone(&release),
    ));
    let state = AppState {
        paths,
        settings,
        release,
        daemon,
    };

    let settings_for_close = Arc::clone(&state.settings);
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            focus_main(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::save_settings,
            commands::engine_check_updates,
            commands::engine_install,
            commands::engine_status,
            commands::daemon_start,
            commands::daemon_stop,
            commands::daemon_restart,
            commands::sync_refresh,
            commands::scan_folder,
            commands::pause_all,
            commands::resume_all,
            commands::add_folder,
            commands::folder_browse,
            commands::folder_need,
            commands::folder_errors,
            commands::folder_events,
            commands::transfers_snapshot,
            commands::case_conflicts,
            commands::resolve_case_conflicts,
            commands::set_folder_paused,
            commands::remove_folder,
            commands::share_folder,
            commands::add_device,
            commands::accept_pending_device,
            commands::set_device_paused,
            commands::remove_device,
            commands::pause_device,
            commands::resume_device,
            commands::open_native_gui,
            updater::update_check,
            updater::update_install,
        ])
        .setup(|app| {
            let state = app.state::<AppState>();
            let daemon = state.daemon.clone();
            let release = state.release.clone();
            let settings = state.settings.clone();

            let menu = MenuBuilder::new(app)
                .text("show", "Show Nadesyncko")
                .separator()
                .text("start", "Start Syncthing")
                .text("stop", "Stop Syncthing")
                .separator()
                .text("quit", "Quit Nadesyncko")
                .build()?;

            let icon = app
                .default_window_icon()
                .cloned()
                .ok_or("the application icon is missing from the Tauri bundle")?;
            let tray = TrayIconBuilder::with_id("main")
                .icon(icon)
                .menu(&menu)
                .tooltip("Nadesyncko — Syncthing stopped")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => focus_main(app),
                    "start" => spawn_start(app),
                    "stop" => spawn_stop(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        focus_main(tray.app_handle());
                    }
                })
                .build(app)?;
            app.manage(tray.clone());

            let daemon_emit = app.handle().clone();
            let tray_for_status = tray.clone();
            let daemon_hook: DaemonSink = Arc::new(move |status| {
                let _ = tray_for_status.set_tooltip(Some(format!(
                    "Nadesyncko — Syncthing {}",
                    status.phase.label()
                )));
                let _ = daemon_emit.emit(DAEMON_EVENT, status);
            });
            let sync_emit = app.handle().clone();
            let sync_hook: SyncSink = Arc::new(move |snapshot| {
                let _ = sync_emit.emit(SYNC_EVENT, snapshot);
            });
            let activity_emit = app.handle().clone();
            let activity_hook: ActivitySink = Arc::new(move |item| {
                let _ = activity_emit.emit(ACTIVITY_EVENT, item);
            });
            let log_emit = app.handle().clone();
            let log_hook: LogSink = Arc::new(move |line| {
                let _ = log_emit.emit(LOG_EVENT, line);
            });
            daemon.set_hooks(DaemonHooks {
                daemon: Some(daemon_hook),
                sync: Some(sync_hook),
                activity: Some(activity_hook),
                log: Some(log_hook),
            });

            let release_emit = app.handle().clone();
            let progress_hook: ProgressSink = Arc::new(move |progress| {
                let _ = release_emit.emit(RELEASE_EVENT, progress);
            });
            release.set_progress_sink(progress_hook);

            let startup_settings = settings.get();
            if startup_settings.auto_start {
                let startup_daemon = Arc::clone(&daemon);
                tauri::async_runtime::spawn(async move {
                    let _ = startup_daemon.start().await;
                });
            }
            if startup_settings.check_binary_updates {
                let update_release = Arc::clone(&release);
                let update_settings = Arc::clone(&settings);
                tauri::async_runtime::spawn(async move {
                    let _ = update_release.check_updates(&update_settings.get()).await;
                });
            }
            if !startup_settings.launch_minimized {
                focus_main(app.handle());
            }

            Ok(())
        })
        .on_window_event(move |window, event| {
            if window.label() != MAIN_WINDOW {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                if settings_for_close.get().close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        });

    let app = builder
        .build(tauri::generate_context!())
        .expect("error while building Nadesyncko");
    let quitting = Arc::new(AtomicBool::new(false));
    app.run(move |handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            if quitting.swap(true, Ordering::SeqCst) {
                return;
            }
            api.prevent_exit();
            let daemon = handle.state::<AppState>().daemon.clone();
            let exit_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let _ = tokio::time::timeout(Duration::from_secs(8), daemon.stop()).await;
                exit_handle.exit(0);
            });
        }
    });
}
