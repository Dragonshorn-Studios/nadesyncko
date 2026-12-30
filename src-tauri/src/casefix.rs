use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::syncthing::SyncthingClient;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseConflictGroup {
    pub key: String,
    pub remote_path: String,
    pub local_path: String,
    pub affected_paths: Vec<String>,
    pub error_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseResolution {
    pub renamed: usize,
    pub failures: Vec<String>,
    pub rescan_warning: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseRename {
    remote_path: String,
    local_path: String,
}

pub fn parse_case_conflict(message: &str) -> Option<(String, String)> {
    let remote_marker = "remote \"";
    let middle_marker = "\" uses different upper or lowercase characters than local \"";
    let start = message.find(remote_marker)? + remote_marker.len();
    let middle = message[start..].find(middle_marker)? + start;
    let remote = &message[start..middle];
    let local_start = middle + middle_marker.len();
    let tail = &message[local_start..];
    let local_end = tail.find("\";")?;
    Some((remote.to_string(), tail[..local_end].to_string()))
}

fn normalized_parts(path: &str) -> Result<Vec<String>> {
    let normalized = path.replace('\\', "/");
    let parts: Vec<String> = normalized
        .split('/')
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect();
    let invalid = parts.is_empty()
        || normalized.starts_with('/')
        || parts
            .iter()
            .any(|part| part == "." || part == ".." || part.contains(':'))
        || path.chars().any(char::is_control);
    if invalid {
        return Err(Error::invalid_request(
            "The conflict path is not a safe relative path inside the synchronized folder.",
        ));
    }
    Ok(parts)
}

fn display_parts(parts: &[String]) -> String {
    parts.join("/")
}

fn conflict_root(remote: &[String], local: &[String]) -> usize {
    remote
        .iter()
        .zip(local.iter())
        .position(|(remote_part, local_part)| {
            remote_part != local_part && remote_part.to_lowercase() == local_part.to_lowercase()
        })
        .map(|index| index + 1)
        .unwrap_or_else(|| remote.len().min(local.len()))
}

pub fn group_case_errors(messages: &[String]) -> Vec<CaseConflictGroup> {
    let mut groups = HashMap::<String, CaseConflictGroup>::new();
    let mut seen = HashSet::new();
    for message in messages {
        let Some((remote, local)) = parse_case_conflict(message) else {
            continue;
        };
        let Ok(remote_parts) = normalized_parts(&remote) else {
            continue;
        };
        let Ok(local_parts) = normalized_parts(&local) else {
            continue;
        };
        let root_len = conflict_root(&remote_parts, &local_parts).max(1);
        let remote_root = display_parts(&remote_parts[..root_len.min(remote_parts.len())]);
        let local_root = display_parts(&local_parts[..root_len.min(local_parts.len())]);
        let key = remote_root.to_lowercase();
        let group = groups
            .entry(key.clone())
            .or_insert_with(|| CaseConflictGroup {
                key,
                remote_path: remote_root,
                local_path: local_root,
                affected_paths: Vec::new(),
                error_count: 0,
            });
        group.error_count += 1;
        if seen.insert(remote.clone()) {
            group.affected_paths.push(remote);
        }
    }
    let mut groups: Vec<_> = groups.into_values().collect();
    groups.sort_by(|a, b| a.remote_path.cmp(&b.remote_path));
    groups
}

pub async fn conflicts_for_folder(
    client: &SyncthingClient,
    folder_id: &str,
) -> Result<Vec<CaseConflictGroup>> {
    let mut messages = Vec::new();
    for page in 1.. {
        let errors = client.error_page(folder_id, page, 500).await?;
        let count = errors.errors.len();
        messages.extend(errors.errors.into_iter().map(|entry| entry.error));
        if count == 0 || count < errors.perpage as usize {
            break;
        }
        if errors.page != page || errors.perpage == 0 {
            return Err(Error::internal("Unexpected folder error pagination."));
        }
    }
    Ok(group_case_errors(&messages))
}

fn join_parts(root: &Path, parts: &[String]) -> PathBuf {
    parts
        .iter()
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

fn temporary_sibling(path: &Path) -> Result<PathBuf> {
    for counter in 0..100u32 {
        let name = format!(".nadesyncko-casefix-{}-{counter}", std::process::id());
        let candidate = path.with_file_name(name);
        if !candidate.try_exists()? {
            return Ok(candidate);
        }
    }
    Err(Error::internal(
        "Could not allocate a temporary rename path.",
    ))
}

fn same_filesystem_object(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn rename_item(root: &Path, remote_path: &str, local_path: &str) -> Result<()> {
    let remote_parts = normalized_parts(remote_path)?;
    let local_parts = normalized_parts(local_path)?;
    if remote_parts.len() != local_parts.len()
        || remote_parts
            .iter()
            .zip(local_parts.iter())
            .any(|(remote, local)| remote.to_lowercase() != local.to_lowercase())
    {
        return Err(Error::invalid_request(
            "These paths differ by more than capitalization. Nadesyncko will not merge or overwrite them automatically.",
        ));
    }
    if remote_parts == local_parts {
        return Err(Error::invalid_request("Those names already match."));
    }

    if remote_parts[..remote_parts.len() - 1] != local_parts[..local_parts.len() - 1] {
        return Err(Error::invalid_request(
            "Fix the parent directory casing first.",
        ));
    }
    let mut parent = root.to_path_buf();
    for part in &local_parts[..local_parts.len() - 1] {
        parent.push(part);
        if !fs::symlink_metadata(&parent)?.is_dir() {
            return Err(Error::invalid_request(
                "Cannot rename through a linked or missing directory.",
            ));
        }
    }
    let remote_abs = join_parts(root, &remote_parts);
    let local_abs = join_parts(root, &local_parts);

    fs::symlink_metadata(&local_abs).map_err(|error| {
        Error::not_found(format!(
            "The local item was not found at {}: {error}",
            local_abs.display()
        ))
    })?;

    if remote_abs.try_exists()? && !same_filesystem_object(&local_abs, &remote_abs) {
        return Err(Error::invalid_request(
            "A different file or directory already uses the remote casing. Nadesyncko stopped before overwriting or merging anything.",
        ));
    }

    let temporary = temporary_sibling(&local_abs)?;
    fs::rename(&local_abs, &temporary).map_err(|error| {
        Error::internal(format!(
            "Could not move the local name aside before renaming: {error}"
        ))
    })?;

    if let Err(error) = fs::rename(&temporary, &remote_abs) {
        let rollback = fs::rename(&temporary, &local_abs);
        return Err(match rollback {
            Ok(()) => Error::internal(format!(
                "The case-safe rename did not complete, so the original name was restored: {error}"
            )),
            Err(rollback_error) => Error::internal(format!(
                "The rename stopped at the temporary name {}. Restore it manually. Initial error: {error}; rollback error: {rollback_error}",
                temporary.display()
            )),
        });
    }

    Ok(())
}

fn rename_batch(root: &Path, items: Vec<CaseRename>) -> (CaseResolution, Vec<String>) {
    let mut scan_paths = Vec::new();
    let mut result = CaseResolution {
        renamed: 0,
        failures: Vec::new(),
        rescan_warning: None,
    };
    let mut seen = HashSet::new();
    for item in items {
        if !seen.insert((item.local_path.clone(), item.remote_path.clone())) {
            continue;
        }
        match rename_item(root, &item.remote_path, &item.local_path) {
            Ok(()) => {
                result.renamed += 1;
                // Syncthing needs both the disappearance and the new spelling.
                scan_paths.push(item.local_path);
                scan_paths.push(item.remote_path);
            }
            Err(error) => result
                .failures
                .push(format!("{} — {}", item.local_path, error.message)),
        }
    }
    (result, scan_paths)
}

pub async fn resolve_case_conflicts(
    client: &SyncthingClient,
    folder_id: &str,
    items: Vec<CaseRename>,
) -> Result<CaseResolution> {
    let root = PathBuf::from(client.folder_path(folder_id).await?);
    if !root.is_absolute() {
        return Err(Error::invalid_request(
            "The Syncthing folder path is not absolute.",
        ));
    }
    let (mut result, scan_paths) = tokio::task::spawn_blocking(move || rename_batch(&root, items))
        .await
        .map_err(|error| Error::internal(format!("Rename worker stopped: {error}")))?;
    if result.renamed > 0 {
        result.rescan_warning = client
            .scan_paths(Some(folder_id), &scan_paths)
            .await
            .err()
            .map(|error| format!("Local renames completed. {}", error.message));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_groups_cascading_case_errors() {
        let first = "dir/file: syncing: remote \"Photos/Cats/One.jpg\" uses different upper or lowercase characters than local \"Photos/cats/One.jpg\"; change the casing on either side to match the other";
        let second = "dir/two: syncing: remote \"Photos/Cats/Two.jpg\" uses different upper or lowercase characters than local \"Photos/cats/Two.jpg\"; change the casing on either side to match the other";
        let groups = group_case_errors(&[first.to_string(), second.to_string()]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].remote_path, "Photos/Cats");
        assert_eq!(groups[0].local_path, "Photos/cats");
        assert_eq!(groups[0].error_count, 2);
    }

    #[test]
    fn parses_windows_separators() {
        let parsed = parse_case_conflict("x: remote \"Photos\\Cats\\One.jpg\" uses different upper or lowercase characters than local \"Photos\\cats\\One.jpg\"; change").unwrap();
        assert_eq!(parsed.0, "Photos\\Cats\\One.jpg");
        assert_eq!(
            normalized_parts(&parsed.0).unwrap(),
            vec!["Photos", "Cats", "One.jpg"]
        );
    }

    #[test]
    fn batch_continues_after_failures_and_deduplicates_roots() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("one"), "first").unwrap();
        fs::create_dir(root.join("two")).unwrap();
        fs::write(root.join("two/item"), "second").unwrap();
        let items = [
            ("one", "One"),
            ("one", "One"),
            ("missing", "Missing"),
            ("two", "other"),
            ("two", "Two"),
            ("../bad", "../Bad"),
        ]
        .into_iter()
        .map(|(local, remote)| CaseRename {
            local_path: local.into(),
            remote_path: remote.into(),
        })
        .collect();
        let (result, paths) = rename_batch(root, items);
        assert_eq!(paths, ["one", "One", "two", "Two"]);
        assert_eq!(result.renamed, 2, "{:?}", result.failures);
        assert_eq!(result.failures.len(), 3);
        assert_eq!(fs::read_to_string(root.join("One")).unwrap(), "first");
        assert_eq!(fs::read_to_string(root.join("Two/item")).unwrap(), "second");
        let names: Vec<_> = fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"One".into()) && names.contains(&"Two".into()));
    }

    #[test]
    fn rejects_unsafe_paths() {
        assert!(normalized_parts("Photos/Cats").is_ok());
        assert!(normalized_parts("../Photos").is_err());
        assert!(normalized_parts("C:/Photos").is_err());
    }
}
