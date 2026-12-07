use super::runtime;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// A start can wait on a UAC prompt, and a new process may take a moment to
/// show its window. Repeated clicks in that time must not start it again.
const STARTUP_GRACE: Duration = Duration::from_secs(10);

enum Launch {
    Pending,
    Started(Instant),
}

static LAUNCHES: LazyLock<Mutex<HashMap<String, Launch>>> = LazyLock::new(Default::default);

fn launches() -> MutexGuard<'static, HashMap<String, Launch>> {
    LAUNCHES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Both managed and custom tools must reuse an existing instance before asking
/// Windows to start an executable (which can prompt for elevation).
pub fn open_exe(path: &str) -> Result<String, String> {
    open_exe_with(path, spawn_exe)
}

fn open_exe_with(
    path: &str,
    spawn: impl FnOnce(&str) -> Result<(), String>,
) -> Result<String, String> {
    let key = runtime::path_key(Path::new(path));
    #[cfg(windows)]
    {
        let pids = runtime::launch_process_ids(Path::new(path));
        if let Some(status) = reuse_running(&pids, &key) {
            return Ok(status.into());
        }
    }
    {
        let mut launches = launches();
        launches.retain(|_, launch| match launch {
            Launch::Pending => true,
            Launch::Started(at) => at.elapsed() < STARTUP_GRACE,
        });
        if matches!(launches.get(&key), Some(Launch::Pending)) {
            return Ok("launching".into());
        }
        launches.insert(key.clone(), Launch::Pending);
    }
    let result = spawn(path);
    let mut launches = launches();
    match result {
        Ok(()) => {
            launches.insert(key, Launch::Started(Instant::now()));
            Ok("launched".into())
        }
        Err(error) => {
            launches.remove(&key);
            Err(error)
        }
    }
}

#[cfg(windows)]
fn reuse_running(pids: &[u32], key: &str) -> Option<&'static str> {
    if pids.is_empty() {
        return None;
    }
    let starting = match launches().get(key) {
        Some(Launch::Pending) => true,
        Some(Launch::Started(at)) => at.elapsed() < STARTUP_GRACE,
        None => false,
    };
    Some(if focus_window(pids) {
        "focused"
    } else if starting {
        "launching"
    } else {
        "running"
    })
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
            if error.raw_os_error()
                == Some(windows_sys::Win32::Foundation::ERROR_ELEVATION_REQUIRED as i32)
            {
                return super::shell_execute_runas(path).map_err(|error| {
                    if super::uac_cancelled(&error) {
                        "已取消管理员授权，工具未启动".to_string()
                    } else {
                        format!("以管理员身份启动失败: {error}")
                    }
                });
            }
            Err(format!("启动失败: {error}"))
        }
    }
}

#[cfg(windows)]
fn find_window(pids: &[u32]) -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowLongW, GetWindowThreadProcessId, IsWindowVisible,
        GWL_EXSTYLE, GW_OWNER, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };
    struct Search<'a> {
        pids: &'a [u32],
        hwnd: HWND,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = &mut *(lparam as *mut Search<'_>);
        // Same candidates as the taskbar: visible, unowned, not a tool window.
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if IsWindowVisible(hwnd) == 0
            || !GetWindow(hwnd, GW_OWNER).is_null()
            || (ex_style & WS_EX_TOOLWINDOW != 0 && ex_style & WS_EX_APPWINDOW == 0)
        {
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
    }
    search.hwnd
}

/// Bring an existing tool window to the front. Returns true only when one of
/// the tool's windows really ended up restored and in the foreground.
#[cfg(windows)]
fn focus_window(pids: &[u32]) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetForegroundWindow, GetWindowThreadProcessId, IsHungAppWindow, IsIconic,
        SetForegroundWindow, ShowWindowAsync, SwitchToThisWindow, GA_ROOTOWNER, SW_RESTORE,
    };
    let hwnd = find_window(pids);
    unsafe {
        // Never block on a frozen tool; report it as running instead.
        if hwnd.is_null() || IsHungAppWindow(hwnd) != 0 {
            return false;
        }
        // Only restore a minimized window; a visible maximized one keeps its size.
        let restored = IsIconic(hwnd) == 0 || ShowWindowAsync(hwnd, SW_RESTORE) != 0;
        if !restored || SetForegroundWindow(hwnd) == 0 {
            // UIPI denies ShowWindow* (ERROR_ACCESS_DENIED) on an elevated tool's
            // window when DevHub is not elevated. The task-switch entry point used
            // by the shell still restores and activates it.
            SwitchToThisWindow(hwnd, 1);
        }
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            let foreground = GetForegroundWindow();
            let mut pid = 0;
            if !foreground.is_null() {
                GetWindowThreadProcessId(foreground, &mut pid);
            }
            if IsIconic(hwnd) == 0
                && (pids.contains(&pid) || GetAncestor(foreground, GA_ROOTOWNER) == hwnd)
            {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn a_launcher_finds_its_child_window_outside_the_entry_directory() {
        use std::os::windows::process::CommandExt;
        use std::path::PathBuf;
        use std::process::{Child, Command, Stdio};
        use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

        struct Fixture {
            root: PathBuf,
            child: Option<Child>,
        }
        impl Drop for Fixture {
            fn drop(&mut self) {
                if let Some(child) = self.child.as_mut() {
                    // Only the test's own offscreen window process is terminated.
                    let _ = child.kill();
                    let _ = child.wait();
                }
                let allowed = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("target/tools-runtime-tests")
                    .canonicalize()
                    .unwrap();
                let root = self.root.canonicalize().unwrap();
                assert!(root.starts_with(&allowed) && root != allowed);
                let _ = std::fs::remove_dir_all(root);
            }
        }

        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/tools-runtime-tests")
            .join(format!("launch-descendant-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut fixture = Fixture { root, child: None };
        // The test runner is the launcher; its child has a different path/name,
        // just as geek.exe launches TEMP/geek64.exe.
        let entry = std::env::current_exe().unwrap();
        let gui = fixture.root.join("window-probe.exe");
        std::fs::copy(&entry, &gui).unwrap();
        let ready = fixture.root.join("ready");
        if ready.exists() {
            std::fs::remove_file(&ready).unwrap();
        }
        fixture.child = Some(
            Command::new(&gui)
                .args([
                    "--exact",
                    "tools::runtime::tests::runtime_window_probe",
                    "--ignored",
                ])
                .env("DEVHUB_TOOL_RUNTIME_PROBE", "accept")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(0x08000000)
                .spawn()
                .unwrap(),
        );
        let child = fixture.child.as_mut().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ready.exists() {
            assert!(
                child.try_wait().unwrap().is_none(),
                "GUI child exited early"
            );
            assert!(Instant::now() < deadline, "GUI child did not become ready");
            std::thread::sleep(Duration::from_millis(20));
        }
        let pids = runtime::launch_process_ids(&entry);
        assert!(pids.contains(&std::process::id()));
        assert!(pids.contains(&child.id()));
        // Other tests may also launch windows from this runner in parallel.
        let gui_pids: Vec<_> = pids.into_iter().filter(|&pid| pid == child.id()).collect();
        let hwnd = find_window(&gui_pids);
        assert!(!hwnd.is_null(), "the launcher's GUI child must be found");
        let mut owner_pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut owner_pid) };
        assert_eq!(owner_pid, child.id());
        assert_eq!(
            runtime::path_key(&runtime::process_exe(owner_pid).unwrap()),
            runtime::path_key(&gui)
        );
    }

    #[test]
    #[ignore = "read-only inspection of a running tool named by DEVHUB_TOOL_LAUNCH_PROBE"]
    fn running_tool_window_probe() {
        use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
        let entry = std::env::var("DEVHUB_TOOL_LAUNCH_PROBE").unwrap();
        let pids = runtime::launch_process_ids(Path::new(&entry));
        let hwnd = find_window(&pids);
        assert!(
            !hwnd.is_null(),
            "no switchable window for {entry}: {pids:?}"
        );
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        println!(
            "entry={entry}; pids={pids:?}; window={hwnd:?}; window_pid={pid}; window_exe={:?}",
            runtime::process_exe(pid)
        );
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

    #[test]
    fn a_start_waiting_for_uac_is_never_repeated() {
        let exe = std::env::current_exe()
            .unwrap()
            .with_extension("pending-uac.exe");
        let path = exe.to_string_lossy().to_string();
        let (entered, wait_entered) = mpsc::channel();
        let (release, wait_release) = mpsc::channel::<()>();
        let first = {
            let path = path.clone();
            std::thread::spawn(move || {
                open_exe_with(&path, move |_| {
                    entered.send(()).unwrap();
                    wait_release.recv().unwrap();
                    Ok(())
                })
            })
        };
        wait_entered.recv().unwrap();
        assert_eq!(
            open_exe_with(&path, |_| panic!("a pending start must not be repeated")).unwrap(),
            "launching"
        );
        release.send(()).unwrap();
        assert_eq!(first.join().unwrap().unwrap(), "launched");
        // A failed or finished start never blocks the next real attempt.
        assert_eq!(
            open_exe_with(&path, |_| Err("UAC canceled".into())).unwrap_err(),
            "UAC canceled"
        );
    }

    #[test]
    fn a_running_tool_without_a_window_is_only_starting_right_after_launch() {
        // The System process (PID 4) is running but never owns a window.
        let windowless = [4];
        assert_eq!(reuse_running(&[], "test:none"), None);
        assert_eq!(
            reuse_running(&windowless, "test:never-started"),
            Some("running")
        );
        launches().insert("test:just-started".into(), Launch::Started(Instant::now()));
        assert_eq!(
            reuse_running(&windowless, "test:just-started"),
            Some("launching")
        );
        launches().insert(
            "test:long-ago".into(),
            Launch::Started(Instant::now() - STARTUP_GRACE),
        );
        assert_eq!(reuse_running(&windowless, "test:long-ago"), Some("running"));
    }
}
