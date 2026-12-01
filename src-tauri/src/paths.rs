use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

pub fn is_dev_build() -> bool {
    cfg!(debug_assertions)
}

fn data_dir_name() -> &'static str {
    if is_dev_build() {
        "Nadesyncko-dev"
    } else {
        "Nadesyncko"
    }
}

#[derive(Debug, Clone)]
pub struct AppPaths {
    /// Small user-specific state: settings and Syncthing's identity/config.
    pub roaming: PathBuf,
    /// Machine-local state: downloaded binaries, database and transient files.
    pub local: PathBuf,
}

impl AppPaths {
    pub fn detect() -> Result<Self> {
        #[cfg(target_os = "windows")]
        {
            let required = |var: &str| {
                env::var_os(var)
                    .map(PathBuf::from)
                    .ok_or_else(|| Error::internal(format!("%{var}% is not set")))
            };
            return Ok(Self {
                roaming: required("APPDATA")?.join(data_dir_name()),
                local: required("LOCALAPPDATA")?.join(data_dir_name()),
            });
        }

        #[cfg(target_os = "macos")]
        {
            let home = env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or_else(|| Error::internal("$HOME is not set"))?;
            let support = home
                .join("Library")
                .join("Application Support")
                .join(data_dir_name());
            return Ok(Self {
                roaming: support.clone(),
                local: support,
            });
        }

        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let home = env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or_else(|| Error::internal("$HOME is not set"))?;
            let roaming = env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".config"))
                .join(data_dir_name());
            let local = env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".local").join("share"))
                .join(data_dir_name());
            return Ok(Self { roaming, local });
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.roaming.join("settings.json")
    }

    pub fn engine_dir(&self) -> PathBuf {
        self.local.join("engine")
    }

    pub fn engine_versions_dir(&self) -> PathBuf {
        self.engine_dir().join("versions")
    }

    pub fn engine_current_file(&self) -> PathBuf {
        self.engine_dir().join("current")
    }

    pub fn download_dir(&self) -> PathBuf {
        self.engine_dir().join("downloads")
    }

    pub fn syncthing_config_dir(&self) -> PathBuf {
        self.roaming.join("syncthing-config")
    }

    pub fn syncthing_data_dir(&self) -> PathBuf {
        self.local.join("syncthing-data")
    }

    pub fn syncthing_config_file(&self) -> PathBuf {
        self.syncthing_config_dir().join("config.xml")
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            &self.roaming,
            &self.local,
            &self.syncthing_config_dir(),
            &self.syncthing_data_dir(),
            &self.engine_versions_dir(),
            &self.download_dir(),
        ] {
            fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

pub fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_builds_use_a_separate_folder() {
        assert_eq!(
            data_dir_name(),
            if is_dev_build() {
                "Nadesyncko-dev"
            } else {
                "Nadesyncko"
            }
        );
    }

    #[test]
    fn syncthing_identity_and_machine_data_are_separate() {
        let paths = AppPaths {
            roaming: PathBuf::from("roaming"),
            local: PathBuf::from("local"),
        };
        assert!(paths.syncthing_config_dir().starts_with("roaming"));
        assert!(paths.syncthing_data_dir().starts_with("local"));
        assert!(paths.engine_dir().starts_with("local"));
    }
}
