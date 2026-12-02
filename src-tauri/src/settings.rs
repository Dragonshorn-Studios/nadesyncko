use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths::{ensure_parent, is_dev_build, AppPaths};

pub fn default_gui_port() -> u16 {
    if is_dev_build() {
        19384
    } else {
        18384
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    /// Loopback port for the embedded Syncthing GUI/API.
    pub gui_port: u16,
    /// Start Syncthing when Nadesyncko starts.
    pub auto_start: bool,
    /// Closing the window hides it in the tray instead of stopping Syncthing.
    pub close_to_tray: bool,
    /// Start with all devices and folders paused.
    pub start_paused: bool,
    /// Check GitHub for newer Syncthing releases.
    pub check_binary_updates: bool,
    /// Optional user-managed syncthing executable. Empty means the managed copy.
    pub custom_binary_path: Option<String>,
    /// Hide the main window after startup; the tray icon remains available.
    pub launch_minimized: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            gui_port: default_gui_port(),
            auto_start: true,
            close_to_tray: true,
            start_paused: false,
            check_binary_updates: true,
            custom_binary_path: None,
            launch_minimized: false,
        }
    }
}

pub fn validate(settings: &Settings) -> Result<()> {
    if settings.gui_port < 1024 {
        return Err(Error::invalid_request(
            "Choose a GUI port between 1024 and 65535.",
        ));
    }
    if let Some(path) = &settings.custom_binary_path {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err(Error::invalid_request(
                "The custom Syncthing path cannot be empty.",
            ));
        }
        if !PathBuf::from(trimmed).is_absolute() {
            return Err(Error::invalid_request(
                "The custom Syncthing path must be absolute.",
            ));
        }
    }
    Ok(())
}

pub struct ConfigStore {
    path: PathBuf,
    settings: Mutex<Settings>,
}

impl ConfigStore {
    pub fn load(paths: &AppPaths) -> Result<Self> {
        let loaded = match fs::read_to_string(paths.settings_file()) {
            Ok(text) => match serde_json::from_str::<Settings>(&text) {
                Ok(settings) if validate(&settings).is_ok() => Some(settings),
                _ => {
                    let _ = fs::copy(
                        paths.settings_file(),
                        paths.settings_file().with_extension("json.broken"),
                    );
                    None
                }
            },
            Err(_) => None,
        };
        Ok(Self {
            path: paths.settings_file(),
            settings: Mutex::new(loaded.unwrap_or_default()),
        })
    }

    pub fn get(&self) -> Settings {
        self.settings.lock().expect("settings lock").clone()
    }

    pub fn update(&self, mut next: Settings) -> Result<Settings> {
        if next
            .custom_binary_path
            .as_deref()
            .is_some_and(str::is_empty)
        {
            next.custom_binary_path = None;
        }
        validate(&next)?;
        let text = serde_json::to_string_pretty(&next)?;
        let tmp = self.path.with_extension("json.tmp");
        ensure_parent(&tmp)?;
        fs::write(&tmp, text)?;
        fs::rename(&tmp, &self.path)?;
        *self.settings.lock().expect("settings lock") = next.clone();
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_round_trip() {
        let settings = Settings::default();
        let json = serde_json::to_string(&settings).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, settings);
        assert!(json.contains(&format!("\"guiPort\":{}", default_gui_port())));
    }

    #[test]
    fn older_settings_files_gain_defaults() {
        let back: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(back, Settings::default());
    }

    #[test]
    fn invalid_values_are_rejected() {
        assert!(validate(&Settings {
            gui_port: 80,
            ..Settings::default()
        })
        .is_err());
        assert!(validate(&Settings {
            custom_binary_path: Some("syncthing".into()),
            ..Settings::default()
        })
        .is_err());
        assert!(validate(&Settings::default()).is_ok());
    }
}
