use std::env;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use flate2::read::GzDecoder;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tar::Archive;
use tokio::sync::Mutex;

use crate::error::{Error, Result};
use crate::paths::{ensure_parent, AppPaths};
use crate::process;
use crate::settings::Settings;

const REPOSITORY: &str = "syncthing/syncthing";
const CHECKSUM_ASSET: &str = "sha256sum.txt.asc";
const USER_AGENT: &str = concat!("nadesyncko/", env!("CARGO_PKG_VERSION"));

pub type ProgressSink = Arc<dyn Fn(ReleaseProgress) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReleasePhase {
    Resolve,
    Download,
    Verify,
    Extract,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseProgress {
    pub phase: ReleasePhase,
    pub version: Option<String>,
    pub received: u64,
    pub total: Option<u64>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BinaryInfo {
    pub path: String,
    pub source: String,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub binary: Option<BinaryInfo>,
    pub managed_version: Option<String>,
    pub latest_version: Option<String>,
    pub update_available: Option<String>,
    pub busy: bool,
    pub last_error: Option<String>,
    pub platform_asset: String,
}

#[derive(Debug, Clone)]
pub struct BinaryResolution {
    pub path: PathBuf,
    pub source: &'static str,
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: Option<u64>,
    digest: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    assets: Vec<GitHubAsset>,
}

impl GitHubRelease {
    fn asset(&self, name: &str) -> Result<&GitHubAsset> {
        self.assets
            .iter()
            .find(|asset| asset.name == name)
            .ok_or_else(|| {
                Error::unavailable(format!(
                    "The latest Syncthing release has no \"{name}\" file."
                ))
            })
    }
}

#[derive(Debug, Clone, Default)]
struct ReleaseState {
    busy: bool,
    last_error: Option<String>,
    latest_version: Option<String>,
    update_available: Option<String>,
}

pub struct ReleaseManager {
    paths: AppPaths,
    client: reqwest::Client,
    state: RwLock<ReleaseState>,
    operation: Mutex<()>,
    progress_sink: RwLock<Option<ProgressSink>>,
}

impl ReleaseManager {
    pub fn new(paths: AppPaths) -> Result<Self> {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(20))
            .build()?;
        Ok(Self {
            paths,
            client,
            state: RwLock::new(ReleaseState::default()),
            operation: Mutex::new(()),
            progress_sink: RwLock::new(None),
        })
    }

    pub fn set_progress_sink(&self, sink: ProgressSink) {
        *self.progress_sink.write().expect("progress sink lock") = Some(sink);
    }

    fn report(&self, progress: ReleaseProgress) {
        if let Some(sink) = self
            .progress_sink
            .read()
            .expect("progress sink lock")
            .as_ref()
        {
            sink(progress);
        }
    }

    pub fn binary_name() -> &'static str {
        if cfg!(target_os = "windows") {
            "syncthing.exe"
        } else {
            "syncthing"
        }
    }

    pub fn platform_asset_name(tag: &str) -> Result<String> {
        let os = if cfg!(target_os = "windows") {
            "windows"
        } else if cfg!(target_os = "macos") {
            "macos"
        } else if cfg!(target_os = "linux") {
            "linux"
        } else {
            return Err(Error::unavailable(
                "This operating system has no prebuilt Syncthing release asset.",
            ));
        };
        let arch = if cfg!(target_arch = "x86_64") {
            "amd64"
        } else if cfg!(target_arch = "aarch64") {
            "arm64"
        } else if cfg!(target_arch = "x86") {
            "386"
        } else if cfg!(all(target_os = "linux", target_arch = "arm")) {
            "arm"
        } else {
            return Err(Error::unavailable(
                "This processor architecture has no prebuilt Syncthing release asset.",
            ));
        };
        let extension = if os == "linux" { "tar.gz" } else { "zip" };
        Ok(format!("syncthing-{os}-{arch}-{tag}.{extension}"))
    }

    fn asset_display_name() -> String {
        Self::platform_asset_name("<version>").unwrap_or_else(|_| "unsupported-platform".into())
    }

    fn managed_binary_for_tag(&self, tag: &str) -> PathBuf {
        self.paths
            .engine_versions_dir()
            .join(tag)
            .join(Self::binary_name())
    }

    pub fn managed_binary(&self) -> Option<PathBuf> {
        let tag = fs::read_to_string(self.paths.engine_current_file()).ok()?;
        let tag = tag.trim();
        if tag.is_empty() || tag.contains(['/', '\\']) {
            return None;
        }
        let path = self.managed_binary_for_tag(tag);
        path.is_file().then_some(path)
    }

    fn managed_version(&self) -> Option<String> {
        fs::read_to_string(self.paths.engine_current_file())
            .ok()
            .map(|tag| tag.trim().to_string())
            .filter(|tag| !tag.is_empty())
    }

    fn find_on_path() -> Option<PathBuf> {
        let path = env::var_os("PATH")?;
        env::split_paths(&path)
            .map(|dir| dir.join(Self::binary_name()))
            .find(|candidate| candidate.is_file())
    }

    pub fn resolve_binary(&self, settings: &Settings) -> Option<BinaryResolution> {
        if let Some(custom) = &settings.custom_binary_path {
            let path = PathBuf::from(custom);
            return path.is_file().then_some(BinaryResolution {
                path,
                source: "custom",
            });
        }
        if let Some(path) = self.managed_binary() {
            return Some(BinaryResolution {
                path,
                source: "managed",
            });
        }
        Self::find_on_path().map(|path| BinaryResolution {
            path,
            source: "system",
        })
    }

    pub async fn binary_version(&self, path: &Path) -> Option<String> {
        let mut command = process::base_command(path);
        command.arg("version");
        let output = process::capture(
            command,
            Duration::from_secs(20),
            "Reading the Syncthing version",
        )
        .await
        .ok()?;
        output.lines().next().and_then(extract_version)
    }

    pub async fn status(&self, settings: &Settings) -> EngineStatus {
        let state = self.state.read().expect("release state lock").clone();
        let resolution = self.resolve_binary(settings);
        let mut binary = None;
        if let Some(resolution) = resolution {
            binary = Some(BinaryInfo {
                version: self.binary_version(&resolution.path).await,
                path: resolution.path.to_string_lossy().to_string(),
                source: resolution.source.to_string(),
            });
        }
        EngineStatus {
            binary,
            managed_version: self.managed_version(),
            latest_version: state.latest_version,
            update_available: state.update_available,
            busy: state.busy,
            last_error: state.last_error,
            platform_asset: Self::asset_display_name(),
        }
    }

    async fn latest_release(&self) -> Result<GitHubRelease> {
        let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
        let response = self.client.get(url).send().await?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::unavailable(format!(
                "Could not look up the latest Syncthing release (GitHub answered {status})."
            )));
        }
        Ok(response.json::<GitHubRelease>().await?)
    }

    pub async fn check_updates(&self, settings: &Settings) -> Result<Option<String>> {
        let release = self.latest_release().await?;
        let latest = release.tag_name;
        let current = match self.resolve_binary(settings) {
            Some(resolution) => self.binary_version(&resolution.path).await,
            None => None,
        };
        let update = if current.as_deref() == Some(latest.as_str()) {
            None
        } else {
            Some(latest.clone())
        };
        {
            let mut state = self.state.write().expect("release state lock");
            state.latest_version = Some(latest);
            state.update_available = update.clone();
        }
        Ok(update)
    }

    pub async fn install_latest(&self) -> Result<String> {
        let _operation = self.operation.lock().await;
        {
            let mut state = self.state.write().expect("release state lock");
            if state.busy {
                return Err(Error::unavailable(
                    "A Syncthing download is already running.",
                ));
            }
            state.busy = true;
            state.last_error = None;
        }

        let outcome = self.install_inner().await;
        {
            let mut state = self.state.write().expect("release state lock");
            state.busy = false;
            match &outcome {
                Ok(tag) => {
                    state.latest_version = Some(tag.clone());
                    state.update_available = None;
                    state.last_error = None;
                }
                Err(error) => state.last_error = Some(error.message.clone()),
            }
        }

        match outcome {
            Ok(tag) => {
                self.report(ReleaseProgress {
                    phase: ReleasePhase::Done,
                    version: Some(tag.clone()),
                    received: 0,
                    total: None,
                    message: None,
                });
                Ok(tag)
            }
            Err(error) => {
                self.report(ReleaseProgress {
                    phase: ReleasePhase::Failed,
                    version: None,
                    received: 0,
                    total: None,
                    message: Some(error.message.clone()),
                });
                Err(error)
            }
        }
    }

    async fn install_inner(&self) -> Result<String> {
        self.report(ReleaseProgress {
            phase: ReleasePhase::Resolve,
            version: None,
            received: 0,
            total: None,
            message: None,
        });
        let release = self.latest_release().await?;
        let tag = release.tag_name.clone();
        let asset_name = Self::platform_asset_name(&tag)?;
        let asset = release.asset(&asset_name)?;
        let checksum_asset = release.asset(CHECKSUM_ASSET)?;
        let signed_checksums = self
            .fetch_text(&checksum_asset.browser_download_url)
            .await?;
        let expected = checksum_for(&signed_checksums, &asset_name)?;

        if let Some(digest) = &asset.digest {
            if let Some(api_hash) = digest.strip_prefix("sha256:") {
                if !api_hash.eq_ignore_ascii_case(&expected) {
                    return Err(Error::internal(
                        "GitHub's asset digest disagrees with Syncthing's signed checksum list.",
                    ));
                }
            }
        }

        self.report(ReleaseProgress {
            phase: ReleasePhase::Download,
            version: Some(tag.clone()),
            received: 0,
            total: asset.size,
            message: None,
        });
        let archive = self.paths.download_dir().join(&asset_name);
        self.download(&asset.browser_download_url, asset.size, &archive, &tag)
            .await?;

        self.report(ReleaseProgress {
            phase: ReleasePhase::Verify,
            version: Some(tag.clone()),
            received: 0,
            total: None,
            message: None,
        });
        let actual = sha256_of(&archive)?;
        if actual != expected {
            let _ = fs::remove_file(&archive);
            return Err(Error::internal("The downloaded Syncthing archive did not match its published checksum, so it was discarded."));
        }

        self.report(ReleaseProgress {
            phase: ReleasePhase::Extract,
            version: Some(tag.clone()),
            received: 0,
            total: None,
            message: None,
        });
        let binary = self.managed_binary_for_tag(&tag);
        extract_binary(&archive, &binary)?;
        ensure_parent(&self.paths.engine_current_file())?;
        fs::write(self.paths.engine_current_file(), format!("{tag}\n"))?;
        let _ = fs::remove_file(&archive);
        Ok(tag)
    }

    async fn fetch_text(&self, url: &str) -> Result<String> {
        let response = self.client.get(url).send().await?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::unavailable(format!(
                "A download from GitHub failed (HTTP {status})."
            )));
        }
        Ok(response.text().await?)
    }

    async fn download(
        &self,
        url: &str,
        expected_size: Option<u64>,
        dest: &Path,
        tag: &str,
    ) -> Result<()> {
        ensure_parent(dest)?;
        let mut response = self.client.get(url).send().await?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::unavailable(format!(
                "A download from GitHub failed (HTTP {status})."
            )));
        }
        let total = response.content_length().or(expected_size);
        let part = dest.with_extension("download");
        let mut file = tokio::fs::File::create(&part).await?;
        let mut received = 0u64;
        let mut last_report = Instant::now() - Duration::from_secs(1);
        while let Some(chunk) = response.chunk().await? {
            tokio::io::AsyncWriteExt::write_all(&mut file, &chunk).await?;
            received += chunk.len() as u64;
            if last_report.elapsed() >= Duration::from_millis(180) {
                last_report = Instant::now();
                self.report(ReleaseProgress {
                    phase: ReleasePhase::Download,
                    version: Some(tag.to_string()),
                    received,
                    total,
                    message: None,
                });
            }
        }
        tokio::io::AsyncWriteExt::flush(&mut file).await?;
        drop(file);
        fs::rename(&part, dest)?;
        self.report(ReleaseProgress {
            phase: ReleasePhase::Download,
            version: Some(tag.to_string()),
            received,
            total,
            message: None,
        });
        Ok(())
    }
}

pub fn extract_version(line: &str) -> Option<String> {
    let re = Regex::new(r"v\d+\.\d+\.\d+(?:[-.][A-Za-z0-9.]+)?").expect("valid regex");
    re.find(line).map(|found| found.as_str().to_string())
}

pub fn checksum_for(signed_text: &str, file: &str) -> Result<String> {
    let want = file.to_ascii_lowercase();
    signed_text
        .lines()
        .map(str::trim)
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            let hash = parts.next()?;
            let name = parts.next()?.trim_start_matches('*');
            let is_hash = hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit());
            (name.eq_ignore_ascii_case(&want) && is_hash).then(|| hash.to_ascii_lowercase())
        })
        .ok_or_else(|| Error::internal(format!("The published checksums do not list \"{file}\".")))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_of(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

fn extract_binary(archive: &Path, dest: &Path) -> Result<()> {
    ensure_parent(dest)?;
    if archive.extension().and_then(|ext| ext.to_str()) == Some("zip") {
        extract_zip_binary(archive, dest)
    } else {
        extract_tgz_binary(archive, dest)
    }
}

fn write_binary_part(reader: &mut impl Read, dest: &Path) -> Result<()> {
    let part = dest.with_extension("download");
    let mut out = File::create(&part)?;
    std::io::copy(reader, &mut out)?;
    out.flush()?;
    drop(out);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&part, fs::Permissions::from_mode(0o755))?;
    }
    fs::rename(&part, dest)?;
    Ok(())
}

fn extract_zip_binary(archive: &Path, dest: &Path) -> Result<()> {
    let file = File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file)?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name()?.to_string();
        let Some(file_name) = name.rsplit('/').next() else {
            continue;
        };
        if file_name.eq_ignore_ascii_case(ReleaseManager::binary_name()) {
            return write_binary_part(&mut entry, dest);
        }
    }
    Err(Error::internal(
        "The Syncthing archive did not contain the Syncthing executable.",
    ))
}

fn extract_tgz_binary(archive: &Path, dest: &Path) -> Result<()> {
    let file = File::open(archive)?;
    let decoder = GzDecoder::new(file);
    let mut tar = Archive::new(decoder);
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?;
        let is_binary = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == ReleaseManager::binary_name());
        if is_binary {
            return write_binary_part(&mut entry, dest);
        }
    }
    Err(Error::internal(
        "The Syncthing archive did not contain the Syncthing executable.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_lookup_reads_clearsigned_checksum_lines() {
        let sums = "-----BEGIN PGP SIGNED MESSAGE-----\nHash: SHA256\n\nabc0000000000000000000000000000000000000000000000000000000000000  syncthing-windows-amd64-v2.1.7.zip\n-----BEGIN PGP SIGNATURE-----\n";
        assert_eq!(
            checksum_for(sums, "syncthing-windows-amd64-v2.1.7.zip").unwrap(),
            "abc0000000000000000000000000000000000000000000000000000000000000"
        );
        assert!(checksum_for(sums, "missing.zip").is_err());
    }

    #[test]
    fn version_is_extracted_from_syncthing_output() {
        assert_eq!(
            extract_version("syncthing v2.1.7 \"Hafnium Hornet\" (go1.25 windows-amd64)"),
            Some("v2.1.7".into())
        );
        assert_eq!(extract_version("no version"), None);
    }

    #[test]
    fn asset_names_follow_syncthing_release_conventions() {
        let name = ReleaseManager::platform_asset_name("v2.1.7").unwrap();
        assert!(name.starts_with("syncthing-"));
        assert!(name.ends_with("-v2.1.7.zip") || name.ends_with("-v2.1.7.tar.gz"));
    }

    #[test]
    fn sha256_hashes_file_contents() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("abc.bin");
        fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_of(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
