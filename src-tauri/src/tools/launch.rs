use std::path::Path;

/// Both managed and custom tools must reuse an existing instance before asking
/// Windows to start an executable (which can prompt for elevation).
pub fn open_exe(path: &str) -> Result<String, String> {
    open_exe_with(path, spawn_exe)
}

fn open_exe_with(
    path: &str,
    spawn: impl FnOnce(&str) -> Result<(), String>,
) -> Result<String, String> {
    #[cfg(windows)]
    {
        let pids = running_pids(path);
        if !pids.is_empty() {
            return Ok(if focus_window(&pids) {
                "focused"
            } else {
                "running"
            }
            .into());
        }
    }
    spawn(path)?;
    Ok("launched".into())
}

fn spawn_exe(path: &str) -> Result<(), String> {
    let mut cmd = std::process::Command::new(path);
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            cmd.current_dir(parent);
        }
    }
    match cmd.spawn() {
        Ok(_) => Ok(()),
        Err(error) => {
            #[cfg(windows)]
            if error.raw_os_error() == Some(740) {
                return super::shell_execute_runas(path, "");
            }
            Err(format!("启动失败: {error}"))
        }
    }
}

#[cfg(windows)]
fn path_key(path: &str) -> String {
    let resolved = Path::new(path)
        .canonicalize()
        .unwrap_or_else(|_| path.into());
    normalize_path_key(&resolved.to_string_lossy())
}

#[cfg(windows)]
fn normalize_path_key(path: &str) -> String {
    let key = path.replace('/', "\\").to_lowercase();
    if let Some(unc) = key.strip_prefix("\\\\?\\unc\\") {
        format!("\\\\{unc}")
    } else {
        key.strip_prefix("\\\\?\\").unwrap_or(&key).to_string()
    }
}

/// Limited query access allows a normal DevHub process to identify elevated
/// tools without requesting VM_READ access or elevating DevHub itself.
#[cfg(windows)]
fn process_exe(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buffer = vec![0u16; 32768];
        let mut length = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut length);
        CloseHandle(handle);
        (ok != 0).then(|| String::from_utf16_lossy(&buffer[..length as usize]))
    }
}

#[cfg(windows)]
fn running_pids(path: &str) -> Vec<u32> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let wanted = path_key(path);
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::new());
    system
        .processes()
        .keys()
        .filter_map(|pid| {
            let pid = pid.as_u32();
            process_exe(pid)
                .filter(|exe| path_key(exe) == wanted)
                .map(|_| pid)
        })
        .collect()
}

#[cfg(windows)]
fn focus_window(pids: &[u32]) -> bool {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindow, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible, SetForegroundWindow, ShowWindowAsync, GW_OWNER, SW_RESTORE,
    };
    struct Search<'a> {
        pids: &'a [u32],
        hwnd: HWND,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = &mut *(lparam as *mut Search<'_>);
        if IsWindowVisible(hwnd) == 0 || !GetWindow(hwnd, GW_OWNER).is_null() {
            return 1;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if search.pids.contains(&pid) {
            search.hwnd = hwnd;
            return 0;
        }
        1
    }
    let mut search = Search {
        pids,
        hwnd: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(Some(callback), &mut search as *mut Search<'_> as LPARAM);
        if search.hwnd.is_null() {
            return false;
        }
        if IsIconic(search.hwnd) != 0 {
            // Do not block on another application's UI thread or restore a
            // maximized window to normal size when it is already visible.
            ShowWindowAsync(search.hwnd, SW_RESTORE);
        }
        SetForegroundWindow(search.hwnd) != 0 || GetForegroundWindow() == search.hwnd
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn paths_match_across_case_separators_and_extended_prefixes() {
        assert_eq!(
            normalize_path_key(r"\\?\D:\tools\Geek.exe"),
            normalize_path_key("d:/tools/geek.exe")
        );
        assert_eq!(
            normalize_path_key(r"\\?\UNC\server\share\app.exe"),
            normalize_path_key(r"\\server\share\app.exe")
        );
        assert_ne!(
            normalize_path_key("D:/one/geek.exe"),
            normalize_path_key("D:/two/geek.exe")
        );
    }

    #[test]
    fn limited_query_finds_the_actual_executable() {
        let exe = std::env::current_exe().unwrap();
        let queried = process_exe(std::process::id()).unwrap();
        assert_eq!(path_key(&queried), path_key(&exe.to_string_lossy()));
        assert!(running_pids(&exe.to_string_lossy()).contains(&std::process::id()));
        assert!(process_exe(0).is_none());
    }

    #[test]
    fn an_existing_process_never_reaches_the_spawn_or_uac_branch() {
        let exe = std::env::current_exe().unwrap();
        let status = open_exe_with(&exe.to_string_lossy(), |_| {
            panic!("an existing instance must never be launched again")
        })
        .unwrap();
        assert!(matches!(status.as_str(), "focused" | "running"));
    }

    #[test]
    fn an_absent_process_starts_and_preserves_launch_errors() {
        let exe = std::env::current_exe()
            .unwrap()
            .with_extension("not-running.exe");
        let path = exe.to_string_lossy();
        let mut starts = 0;
        assert_eq!(
            open_exe_with(&path, |actual| {
                assert_eq!(actual, path);
                starts += 1;
                Ok(())
            })
            .unwrap(),
            "launched"
        );
        assert_eq!(starts, 1);
        assert_eq!(
            open_exe_with(&path, |_| Err("UAC canceled".into())).unwrap_err(),
            "UAC canceled"
        );
    }
}
