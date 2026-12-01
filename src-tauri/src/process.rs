use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::time::timeout;

use crate::error::{Error, Result};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn base_command(exe: &Path) -> Command {
    let mut command = Command::new(exe);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    hide_console(&mut command);
    command
}

#[cfg(target_os = "windows")]
fn hide_console(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(target_os = "windows"))]
fn hide_console(_command: &mut Command) {}

pub async fn capture(mut command: Command, wait: Duration, what: &str) -> Result<String> {
    let mut child = command.spawn().map_err(|err| {
        Error::unavailable(format!("{what}: the tool could not be started ({err})."))
    })?;
    let stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| Error::internal("child stdout pipe missing"))?;
    let stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| Error::internal("child stderr pipe missing"))?;

    let stdout_task = tokio::spawn(async move {
        let mut lines = BufReader::new(stdout_pipe).lines();
        let mut text = String::new();
        while let Ok(Some(line)) = lines.next_line().await {
            text.push_str(&line);
            text.push('\n');
        }
        text
    });
    let stderr_task = tokio::spawn(async move {
        let mut lines = BufReader::new(stderr_pipe).lines();
        let mut text = String::new();
        while let Ok(Some(line)) = lines.next_line().await {
            text.push_str(&line);
            text.push('\n');
        }
        text
    });

    let status = match timeout(wait, child.wait()).await {
        Ok(Ok(status)) => status,
        Ok(Err(err)) => {
            return Err(Error::unavailable(format!(
                "{what}: could not wait for the tool ({err})."
            )))
        }
        Err(_) => {
            let _ = child.start_kill();
            let _ = child.wait().await;
            return Err(Error::unavailable(format!(
                "{what}: the tool did not answer in time."
            )));
        }
    };
    let stdout = stdout_task.await.unwrap_or_default();
    let stderr = stderr_task.await.unwrap_or_default();
    if !status.success() {
        let detail = stderr.lines().next_back().unwrap_or_default().trim();
        let detail = if detail.is_empty() {
            format!("exit status {status}")
        } else {
            detail.to_string()
        };
        return Err(Error::unavailable(format!("{what}: {detail}")));
    }
    Ok(stdout)
}

pub fn force_kill(child: &mut Child) {
    let _ = child.start_kill();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn capture_returns_stdout() {
        let exe = if cfg!(windows) {
            "C:/Windows/System32/where.exe"
        } else {
            "/bin/echo"
        };
        let mut command = base_command(Path::new(exe));
        if cfg!(windows) {
            command.arg("where.exe");
        } else {
            command.arg("hello");
        }
        let out = capture(command, Duration::from_secs(10), "Test")
            .await
            .unwrap();
        assert!(!out.trim().is_empty());
    }
}
