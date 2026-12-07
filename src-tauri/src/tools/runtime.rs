use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolProcessInfo {
    pub pid: u32,
    pub name: String,
    pub exe_path: String,
}

pub(super) fn path_key(path: &Path) -> String {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    normalize_path_key(&resolved.to_string_lossy())
}

fn normalize_path_key(path: &str) -> String {
    let key = path.replace('/', "\\").to_lowercase();
    let key = if let Some(unc) = key.strip_prefix("\\\\?\\unc\\") {
        format!("\\\\{unc}")
    } else {
        key.strip_prefix("\\\\?\\").unwrap_or(&key).to_string()
    };
    key.trim_end_matches('\\').to_string()
}

fn is_tool_exe(exe_key: &str, dir_key: &str) -> bool {
    !dir_key.is_empty()
        && exe_key
            .strip_prefix(dir_key)
            .is_some_and(|rest| rest.starts_with('\\'))
}

/// Limited query access is the only access a non-elevated DevHub gets to an
/// elevated tool; this is the documented API for it and has no MAX_PATH limit
/// (sysinfo uses GetModuleFileNameExW, documented to require PROCESS_VM_READ).
/// Launching and updating share it so both see the same tool processes.
#[cfg(windows)]
pub(super) fn process_exe(pid: u32) -> Option<PathBuf> {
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
        (ok != 0).then(|| String::from_utf16_lossy(&buffer[..length as usize]).into())
    }
}

fn process_snapshot() -> System {
    let mut system = System::new();
    // Windows paths come from process_exe; sysinfo only enumerates there.
    let kind = if cfg!(windows) {
        ProcessRefreshKind::new()
    } else {
        ProcessRefreshKind::new().with_exe(UpdateKind::Always)
    };
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    system
}

fn matching_processes(system: &System, matches: impl Fn(&str) -> bool) -> Vec<ToolProcessInfo> {
    let mut processes: Vec<_> = system
        .processes()
        .iter()
        .filter_map(|(pid, process)| {
            #[cfg(windows)]
            let exe = process_exe(pid.as_u32())?;
            #[cfg(not(windows))]
            let exe = process.exe()?.to_path_buf();
            matches(&path_key(&exe)).then(|| ToolProcessInfo {
                pid: pid.as_u32(),
                name: process.name().to_string_lossy().to_string(),
                exe_path: exe.to_string_lossy().to_string(),
            })
        })
        .collect();
    processes.sort_by_key(|process| process.pid);
    processes
}

/// Match the managed directory, including helper executables and all instances.
/// Names alone must never select another installation of the same application.
pub fn running_processes(install_dir: &Path) -> Vec<ToolProcessInfo> {
    let dir_key = path_key(install_dir);
    matching_processes(&process_snapshot(), |exe| is_tool_exe(exe, &dir_key))
}

/// Find exact entry-point instances first, then their live descendants. Portable
/// launchers can put the actual GUI executable elsewhere (e.g. Geek in TEMP).
/// Keep this expansion exclusive to opening windows, not closing/updating tools.
#[cfg(windows)]
pub(super) fn launch_process_ids(exe: &Path) -> Vec<u32> {
    let system = process_snapshot();
    let wanted = path_key(exe);
    let roots = matching_processes(&system, |key| key == wanted)
        .iter()
        .map(|process| process.pid)
        .collect();
    let links: Vec<_> = system
        .processes()
        .iter()
        .map(|(pid, process)| {
            (
                pid.as_u32(),
                process.parent().map(|pid| pid.as_u32()),
                process.start_time(),
            )
        })
        .collect();
    with_descendants(roots, &links)
}

#[cfg(windows)]
fn with_descendants(mut pids: Vec<u32>, links: &[(u32, Option<u32>, u64)]) -> Vec<u32> {
    use std::collections::{HashMap, HashSet};
    let started: HashMap<_, _> = links.iter().map(|&(pid, _, at)| (pid, at)).collect();
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(pid, parent, at) in links {
        let Some(parent) = parent else { continue };
        // A stale parent PID can now belong to a different, newer process.
        // Unknown creation times cannot establish a relationship either.
        if started
            .get(&parent)
            .is_some_and(|&parent_at| parent_at != 0 && at >= parent_at)
        {
            children.entry(parent).or_default().push(pid);
        }
    }
    let mut seen: HashSet<_> = pids.iter().copied().collect();
    let mut index = 0;
    while index < pids.len() {
        if let Some(descendants) = children.get(&pids[index]) {
            for &pid in descendants {
                if seen.insert(pid) {
                    pids.push(pid);
                }
            }
        }
        index += 1;
    }
    pids.sort_unstable();
    pids
}

pub fn close_running_tool(install_dir: &Path) -> Result<(), String> {
    let processes = running_processes(install_dir);
    if processes.is_empty() {
        return Ok(());
    }
    request_close(&processes)?;
    wait_until_stopped(
        || running_processes(install_dir).is_empty(),
        Duration::from_secs(15),
    )
}

fn wait_until_stopped(mut stopped: impl FnMut() -> bool, timeout: Duration) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    loop {
        if stopped() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err("工具尚未退出，已停止更新。请处理保存提示、结束正在执行的任务，或从托盘退出程序后重试。".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(windows)]
fn request_close(processes: &[ToolProcessInfo]) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{BOOL, ERROR_ACCESS_DENIED, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, GW_OWNER,
        WM_CLOSE,
    };

    struct Windows<'a> {
        processes: &'a [ToolProcessInfo],
        handles: Vec<HWND>,
    }
    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
        let windows = &mut *(data as *mut Windows<'_>);
        if IsWindowVisible(hwnd) != 0 && GetWindow(hwnd, GW_OWNER).is_null() {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if windows.processes.iter().any(|process| process.pid == pid) {
                windows.handles.push(hwnd);
            }
        }
        1
    }
    let mut windows = Windows {
        processes,
        handles: Vec::new(),
    };
    if unsafe { EnumWindows(Some(collect), &mut windows as *mut Windows<'_> as LPARAM) } == 0 {
        return Err(format!(
            "无法检查工具窗口，已停止更新: {}",
            std::io::Error::last_os_error()
        ));
    }
    // Sending WM_CLOSE lets the application save/ask/cancel and clean up itself.
    // Never terminate a process or its tree, including windowless helpers.
    for hwnd in windows.handles {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
        let Some(expected) = processes.iter().find(|process| process.pid == pid) else {
            continue;
        };
        // Revalidate the executable before addressing a possibly reused PID/window.
        if process_exe(pid)
            .is_some_and(|exe| path_key(&exe) == path_key(Path::new(&expected.exe_path)))
            && unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) } == 0
        {
            let error = std::io::Error::last_os_error();
            // UIPI rejects messages to an elevated tool from a non-elevated DevHub.
            return Err(
                if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) {
                    "工具以管理员权限运行，当前 DevHub 为普通权限，无法请求它关闭，已停止更新。请手动退出该工具，或点击「管理员重启」后重试。".into()
                } else {
                    format!("无法请求工具正常关闭，已停止更新。请手动退出后重试: {error}")
                },
            );
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn request_close(_processes: &[ToolProcessInfo]) -> Result<(), String> {
    Err("请手动退出工具后重试更新".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_matching_includes_helpers_but_excludes_other_installations() {
        let dir = path_key(Path::new("D:/managed/tools/editor"));
        for exe in [
            "d:/managed/tools/editor/app.exe",
            "D:/managed/tools/editor/bin/helper.exe",
        ] {
            assert!(is_tool_exe(&path_key(Path::new(exe)), &dir));
        }
        for exe in [
            "D:/other/editor/app.exe",
            "D:/managed/tools/editor-other/app.exe",
            "D:/managed/tools/editor.exe",
        ] {
            assert!(!is_tool_exe(&path_key(Path::new(exe)), &dir));
        }
        assert!(!is_tool_exe("app.exe", ""));
    }

    #[test]
    fn extended_windows_paths_match_regular_paths() {
        assert_eq!(
            normalize_path_key(r"\\?\D:\managed\app"),
            normalize_path_key("d:/managed/app")
        );
        assert_eq!(
            normalize_path_key(r"\\?\UNC\server\share\app"),
            normalize_path_key(r"\\server\share\app")
        );
    }

    #[cfg(windows)]
    #[test]
    fn limited_query_finds_the_actual_executable() {
        let exe = std::env::current_exe().unwrap();
        let queried = process_exe(std::process::id()).unwrap();
        assert_eq!(path_key(&queried), path_key(&exe));
        assert!(launch_process_ids(&exe).contains(&std::process::id()));
        assert!(process_exe(0).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn launch_descendants_include_nested_children_and_exclude_unrelated_processes() {
        let links = [
            (12, Some(11), 102),
            (11, Some(10), 101),
            (10, Some(1), 100),
            (20, Some(1), 100),
            (21, Some(20), 101),
            (30, None, 100),
            (31, Some(30), 100),
        ];
        assert_eq!(with_descendants(vec![10], &links), vec![10, 11, 12]);
        assert_eq!(
            with_descendants(vec![10, 30], &links),
            vec![10, 11, 12, 30, 31]
        );
        assert!(with_descendants(vec![], &links).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn launch_descendants_reject_reused_parent_ids_and_unknown_creation_times() {
        let links = [
            (10, None, 100),
            (11, Some(10), 99),
            (12, Some(11), 101),
            (13, Some(10), 0),
            (20, None, 0),
            (21, Some(20), 101),
        ];
        assert_eq!(with_descendants(vec![10, 20], &links), vec![10, 20]);
    }

    #[test]
    fn a_close_request_only_succeeds_after_every_process_exits() {
        let mut checks = 0;
        wait_until_stopped(
            || {
                checks += 1;
                checks == 2
            },
            Duration::from_secs(1),
        )
        .unwrap();
        assert_eq!(checks, 2);
        let error = wait_until_stopped(|| false, Duration::ZERO).unwrap_err();
        assert!(error.contains("已停止更新"));
        assert!(error.contains("保存提示"));
        wait_until_stopped(|| true, Duration::ZERO).unwrap();
    }

    #[test]
    fn backend_guard_reports_a_real_running_process_before_any_replacement() {
        let exe = std::env::current_exe().unwrap();
        let processes = running_processes(exe.parent().unwrap());
        assert!(processes
            .iter()
            .any(|process| process.pid == std::process::id()));
        let error = super::super::require_tool_stopped(exe.parent().unwrap()).unwrap_err();
        let json = serde_json::to_value(error).unwrap();
        assert_eq!(json["kind"], "running");
        assert!(json["processes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|process| process["pid"] == std::process::id()));
    }

    #[cfg(windows)]
    #[test]
    fn normal_close_exits_a_real_window_and_a_canceled_close_times_out() {
        use std::os::windows::process::CommandExt;
        use std::process::{Child, Command, Stdio};
        struct Probe(Child);
        impl Drop for Probe {
            fn drop(&mut self) {
                // This is only the copied test fixture inside the workspace.
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        for mode in ["accept", "cancel"] {
            let root = std::env::current_dir()
                .unwrap()
                .join("target/tools-runtime-tests")
                .join(format!("{}-{mode}", std::process::id()));
            std::fs::create_dir_all(&root).unwrap();
            let exe = root.join("window-probe.exe");
            std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
            let mut probe = Probe(
                Command::new(&exe)
                    .args([
                        "--exact",
                        "tools::runtime::tests::runtime_window_probe",
                        "--ignored",
                    ])
                    .env("DEVHUB_TOOL_RUNTIME_PROBE", mode)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(0x08000000)
                    .spawn()
                    .unwrap(),
            );
            let ready = root.join("ready");
            let deadline = Instant::now() + Duration::from_secs(10);
            while !ready.exists() {
                assert!(
                    probe.0.try_wait().unwrap().is_none(),
                    "window probe exited before readiness"
                );
                assert!(
                    Instant::now() < deadline,
                    "window probe failed to become ready"
                );
                std::thread::sleep(Duration::from_millis(20));
            }
            let processes = running_processes(&root);
            assert_eq!(processes.len(), 1);
            assert_eq!(processes[0].pid, probe.0.id());
            request_close(&processes).unwrap();
            if mode == "accept" {
                wait_until_stopped(
                    || running_processes(&root).is_empty(),
                    Duration::from_secs(5),
                )
                .unwrap();
                assert!(probe.0.wait().unwrap().success());
            } else {
                assert!(wait_until_stopped(
                    || running_processes(&root).is_empty(),
                    Duration::from_millis(300)
                )
                .is_err());
                assert!(
                    probe.0.try_wait().unwrap().is_none(),
                    "a canceled close must leave the process alive"
                );
                assert!(super::super::require_tool_stopped(&root).is_err());
            }
            drop(probe);
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "child fixture launched only by the real-window test"]
    fn runtime_window_probe() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, IsWindow,
            PeekMessageW, TranslateMessage, MSG, PM_REMOVE, WM_CLOSE, WS_OVERLAPPEDWINDOW,
            WS_VISIBLE,
        };
        let exe = std::env::current_exe().unwrap();
        assert_eq!(exe.file_name().unwrap(), "window-probe.exe");
        let mode = std::env::var("DEVHUB_TOOL_RUNTIME_PROBE").unwrap();
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let title: Vec<u16> = "DevHub update test\0".encode_utf16().collect();
        unsafe {
            // A visible but offscreen fixture; never interacts with the user's windows.
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                -32000,
                -32000,
                20,
                20,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            std::fs::write(exe.parent().unwrap().join("ready"), b"ready").unwrap();
            let deadline = Instant::now() + Duration::from_secs(20);
            while IsWindow(hwnd) != 0 && Instant::now() < deadline {
                let mut message: MSG = std::mem::zeroed();
                while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if message.message == WM_CLOSE && mode == "cancel" {
                        continue;
                    }
                    if message.message == WM_CLOSE {
                        DefWindowProcW(
                            message.hwnd,
                            message.message,
                            message.wParam,
                            message.lParam,
                        );
                    } else {
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            if IsWindow(hwnd) != 0 {
                DestroyWindow(hwnd);
            }
        }
    }
}
