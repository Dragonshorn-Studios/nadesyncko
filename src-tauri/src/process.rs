use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::time::timeout;

use crate::error::{Error, Result};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(target_os = "windows")]
const CREATE_SUSPENDED: u32 = 0x0000_0004;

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

pub fn suspended_base_command(exe: &Path) -> Command {
    let mut command = base_command(exe);
    make_suspended(&mut command);
    command
}

#[cfg(target_os = "windows")]
fn make_suspended(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
}

#[cfg(not(target_os = "windows"))]
fn make_suspended(_command: &mut Command) {}

pub struct KillOnCloseGuard {
    #[cfg(target_os = "windows")]
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(target_os = "windows")]
unsafe impl Send for KillOnCloseGuard {}
#[cfg(target_os = "windows")]
unsafe impl Sync for KillOnCloseGuard {}

#[cfg(target_os = "windows")]
impl Drop for KillOnCloseGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

pub fn resume_suspended_child(child: &Child) -> Result<()> {
    resume_suspended_child_platform(child)
}

#[cfg(target_os = "windows")]
fn resume_suspended_child_platform(child: &Child) -> Result<()> {
    use std::mem::size_of;

    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

    let pid = child
        .id()
        .ok_or_else(|| Error::internal("Syncthing exited before it could be resumed."))?;
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
            return Err(Error::internal(format!(
                "Windows could not enumerate Syncthing's initial thread: {}",
                std::io::Error::last_os_error()
            )));
        }
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..THREADENTRY32::default()
        };
        let mut thread_id = None;
        let mut has_entry = Thread32First(snapshot, &mut entry) != 0;
        while has_entry {
            if entry.th32OwnerProcessID == pid {
                thread_id = Some(entry.th32ThreadID);
                break;
            }
            has_entry = Thread32Next(snapshot, &mut entry) != 0;
        }
        let _ = CloseHandle(snapshot);
        let thread_id = thread_id.ok_or_else(|| {
            Error::internal("Windows could not find Syncthing's suspended initial thread.")
        })?;
        let thread = OpenThread(THREAD_SUSPEND_RESUME, 0, thread_id);
        if thread.is_null() {
            return Err(Error::internal(format!(
                "Windows could not open Syncthing's initial thread: {}",
                std::io::Error::last_os_error()
            )));
        }
        let previous = ResumeThread(thread);
        let resume_error = (previous == u32::MAX).then(std::io::Error::last_os_error);
        let _ = CloseHandle(thread);
        if let Some(error) = resume_error {
            return Err(Error::internal(format!(
                "Windows could not resume Syncthing: {error}"
            )));
        }
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn resume_suspended_child_platform(_child: &Child) -> Result<()> {
    Ok(())
}

pub fn kill_with_parent(child: &Child) -> Result<KillOnCloseGuard> {
    kill_with_parent_platform(child)
}

#[cfg(target_os = "windows")]
fn kill_with_parent_platform(child: &Child) -> Result<KillOnCloseGuard> {
    use std::mem::size_of;

    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return Err(Error::internal(format!(
                "Windows could not create the Syncthing job object: {}",
                std::io::Error::last_os_error()
            )));
        }
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const core::ffi::c_void,
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) == 0
        {
            let error = std::io::Error::last_os_error();
            let _ = CloseHandle(job);
            return Err(Error::internal(format!(
                "Windows could not make the Syncthing job kill-on-close: {error}"
            )));
        }
        let process = child.raw_handle().ok_or_else(|| {
            Error::internal("Windows did not return a live Syncthing process handle.")
        })?;
        if AssignProcessToJobObject(job, process) == 0 {
            let error = std::io::Error::last_os_error();
            let _ = CloseHandle(job);
            return Err(Error::internal(format!(
                "Windows could not assign Syncthing to its lifecycle job: {error}"
            )));
        }
        Ok(KillOnCloseGuard { handle: job })
    }
}

#[cfg(not(target_os = "windows"))]
fn kill_with_parent_platform(_child: &Child) -> Result<KillOnCloseGuard> {
    Ok(KillOnCloseGuard {})
}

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

    #[cfg(target_os = "windows")]
    fn direct_child_processes(parent_pid: u32) -> Vec<u32> {
        use std::mem::size_of;

        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32First, Process32Next, PROCESSENTRY32,
            TH32CS_SNAPPROCESS,
        };

        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
                return Vec::new();
            }
            let mut entry = PROCESSENTRY32 {
                dwSize: size_of::<PROCESSENTRY32>() as u32,
                ..PROCESSENTRY32::default()
            };
            let mut result = Vec::new();
            let mut has_entry = Process32First(snapshot, &mut entry) != 0;
            while has_entry {
                if entry.th32ParentProcessID == parent_pid {
                    result.push(entry.th32ProcessID);
                }
                has_entry = Process32Next(snapshot, &mut entry) != 0;
            }
            let _ = CloseHandle(snapshot);
            result
        }
    }

    #[cfg(target_os = "windows")]
    fn process_exists(pid: u32) -> bool {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };

        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                false
            } else {
                let _ = CloseHandle(process);
                true
            }
        }
    }

    #[cfg(target_os = "windows")]
    #[tokio::test]
    async fn closing_lifecycle_guard_terminates_child() {
        let mut command = suspended_base_command(Path::new("C:/Windows/System32/ping.exe"));
        command.arg("-n").arg("30").arg("127.0.0.1");
        let mut child = command.spawn().unwrap();
        assert!(child.try_wait().unwrap().is_none());
        let guard = kill_with_parent(&child).unwrap();
        resume_suspended_child(&child).unwrap();
        drop(guard);
        let started = std::time::Instant::now();
        tokio::time::timeout(Duration::from_secs(5), child.wait())
            .await
            .expect("job object should terminate the child")
            .unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[cfg(target_os = "windows")]
    #[tokio::test]
    async fn closing_lifecycle_guard_terminates_the_process_tree() {
        let mut command = suspended_base_command(Path::new("C:/Windows/System32/cmd.exe"));
        command.arg("/C").arg("ping.exe -n 30 127.0.0.1 >NUL");
        let mut child = command.spawn().unwrap();
        let parent_pid = child.id().unwrap();
        let guard = kill_with_parent(&child).unwrap();
        resume_suspended_child(&child).unwrap();

        let mut descendants = Vec::new();
        for _ in 0..40 {
            descendants = direct_child_processes(parent_pid);
            if !descendants.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!descendants.is_empty());

        drop(guard);
        tokio::time::timeout(Duration::from_secs(5), child.wait())
            .await
            .expect("job object should terminate the parent")
            .unwrap();
        for _ in 0..40 {
            if descendants.iter().all(|pid| !process_exists(*pid)) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("job object left descendant processes running: {descendants:?}");
    }
}
