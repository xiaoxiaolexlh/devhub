//! Adaptive native cursor sampling. No file reads or WebView messages on idle ticks.
use crate::{commands, settings::Settings};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{Emitter, Listener, Manager, WebviewUrl, WebviewWindowBuilder};

pub const WINDOW: &str = "ai-edge";
const FAR: Duration = Duration::from_millis(200);
const NEAR: Duration = Duration::from_millis(50);
const DWELL: Duration = Duration::from_millis(200);
const LEAVE: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
impl Rect {
    fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}
#[derive(Clone, Copy)]
struct Sample {
    x: i32,
    y: i32,
    screen: Rect,
    exposed: bool,
    dragging: bool,
}
impl Sample {
    fn near(self, left: bool) -> bool {
        let distance = if left {
            self.x - self.screen.left
        } else {
            self.screen.right - 1 - self.x
        };
        (0..=64).contains(&distance)
    }
    fn trigger(self, left: bool) -> bool {
        let distance = if left {
            self.x - self.screen.left
        } else {
            self.screen.right - 1 - self.x
        };
        let mid = (self.screen.top + self.screen.bottom) / 2;
        let half = ((self.screen.bottom - self.screen.top) / 4).min(180);
        self.exposed
            && !self.dragging
            && (0..=3).contains(&distance)
            && (self.y - mid).abs() <= half
    }
}
#[derive(Default)]
struct Detector {
    entered: Option<Instant>,
    departed: Option<Instant>,
    screen: Option<Rect>,
}
#[derive(Debug, PartialEq)]
enum Action {
    Show,
    Hide,
}
impl Detector {
    fn step(
        &mut self,
        now: Instant,
        sample: Sample,
        left: bool,
        bounds: Option<Rect>,
        suppressed: bool,
    ) -> (Option<Action>, Duration) {
        if self.screen != Some(sample.screen) {
            *self = Self {
                screen: Some(sample.screen),
                ..Default::default()
            };
        }
        if let Some(bounds) = bounds {
            self.entered = None;
            if bounds.contains(sample.x, sample.y)
                || (sample.screen.contains(bounds.left, bounds.top) && sample.trigger(left))
                || sample.dragging
            {
                self.departed = None;
            } else if now.duration_since(*self.departed.get_or_insert(now)) >= LEAVE {
                self.departed = None;
                return (Some(Action::Hide), NEAR);
            }
            (None, NEAR)
        } else {
            self.departed = None;
            if !suppressed && sample.trigger(left) {
                if now.duration_since(*self.entered.get_or_insert(now)) >= DWELL {
                    self.entered = None;
                    return (Some(Action::Show), NEAR);
                }
            } else {
                self.entered = None;
            }
            (None, if sample.near(left) { NEAR } else { FAR })
        }
    }
}

struct Control {
    enabled: bool,
    left: bool,
    generation: u64,
    bounds: Option<Rect>,
    suppressed: bool,
    quit: bool,
}
pub struct Runtime {
    control: Mutex<Control>,
    wake: Condvar,
    pending: AtomicBool,
    #[cfg(test)]
    samples: std::sync::atomic::AtomicU64,
}

pub fn setup(app: &tauri::AppHandle, settings: &Settings) -> Result<(), String> {
    let builder =
        WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html?ai-edge".into()))
            .title("DevHub AI 配置")
            .inner_size(380.0, 520.0)
            .resizable(false)
            .decorations(false)
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .background_color(tauri::window::Color(15, 23, 42, 255));
    #[cfg(test)]
    let builder = builder.data_directory(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/ai-edge-native/webview"),
    );
    let window = builder.build().map_err(|e| e.to_string())?;
    let _ = window.set_background_color(Some(crate::window_bg_color(&window, &settings.theme)));
    let runtime = Arc::new(Runtime {
        control: Mutex::new(Control {
            enabled: active(settings),
            left: settings.ai_edge.side == "left",
            generation: 0,
            bounds: None,
            suppressed: false,
            quit: false,
        }),
        wake: Condvar::new(),
        pending: AtomicBool::new(false),
        #[cfg(test)]
        samples: std::sync::atomic::AtomicU64::new(0),
    });
    app.manage(runtime.clone());
    let changed_app = app.clone();
    app.listen("devhub:settings-changed", move |_| {
        let settings = commands::get_settings();
        let runtime = changed_app.state::<Arc<Runtime>>();
        {
            let mut c = runtime.control.lock().unwrap();
            c.enabled = active(&settings);
            c.left = settings.ai_edge.side == "left";
            c.generation += 1;
        }
        runtime.wake.notify_all();
        let handle = changed_app.clone();
        let _ = changed_app.run_on_main_thread(move || {
            let _ = hide(&handle);
        });
    });
    let handle = app.clone();
    std::thread::Builder::new()
        .name("ai-edge-cursor".into())
        .spawn(move || monitor(handle, runtime))
        .map_err(|e| e.to_string())?;
    Ok(())
}
fn active(settings: &Settings) -> bool {
    settings.ai_edge.enabled && settings.ai_config_tools.iter().any(|t| t.edge_visible())
}
pub fn stop(app: &tauri::AppHandle) {
    if let Some(runtime) = app.try_state::<Arc<Runtime>>() {
        runtime.control.lock().unwrap().quit = true;
        runtime.wake.notify_all();
    }
}

fn monitor(app: tauri::AppHandle, runtime: Arc<Runtime>) {
    let mut detector = Detector::default();
    let mut previous = 0;
    let mut native = NativeSampler::default();
    loop {
        let mut control = runtime.control.lock().unwrap();
        while !control.enabled && !control.quit {
            detector = Detector::default();
            control = runtime.wake.wait(control).unwrap();
        }
        if control.quit {
            return;
        }
        let (generation, left, bounds, suppressed) = (
            control.generation,
            control.left,
            control.bounds,
            control.suppressed,
        );
        drop(control);
        if generation != previous {
            detector = Detector::default();
            previous = generation;
        }
        let mut interval = FAR;
        #[cfg(test)]
        runtime.samples.fetch_add(1, Ordering::Relaxed);
        if let Some(sample) = native.sample(left) {
            if suppressed && !sample.trigger(left) {
                runtime.control.lock().unwrap().suppressed = false;
            }
            if !runtime.pending.load(Ordering::Acquire) {
                let (action, next) =
                    detector.step(Instant::now(), sample, left, bounds, suppressed);
                interval = next;
                if let Some(action) = action {
                    runtime.pending.store(true, Ordering::Release);
                    let handle = app.clone();
                    let state = runtime.clone();
                    if app
                        .run_on_main_thread(move || {
                            let c = state.control.lock().unwrap();
                            let valid = c.enabled && c.generation == generation && !c.quit;
                            let current_bounds = c.bounds;
                            let suppressed = c.suppressed;
                            drop(c);
                            if valid {
                                // Recheck after dispatch; the pointer may have moved while the UI was busy.
                                if let Some(current) = NativeSampler::default().sample(left) {
                                    let result = match action {
                                        Action::Show
                                            if current.trigger(left)
                                                && !suppressed
                                                && current.screen == sample.screen =>
                                        {
                                            show(&handle, current, left)
                                        }
                                        Action::Hide
                                            if !current_bounds.is_some_and(|r| {
                                                r.contains(current.x, current.y)
                                            }) && !current_bounds.is_some_and(|r| {
                                                current.screen.contains(r.left, r.top)
                                                    && current.trigger(left)
                                            }) && !current.dragging =>
                                        {
                                            set_hidden(&handle, false)
                                        }
                                        _ => Ok(()),
                                    };
                                    if let Err(e) = result {
                                        eprintln!("AI 浮窗操作失败: {e}");
                                    }
                                }
                            }
                            state.pending.store(false, Ordering::Release);
                        })
                        .is_err()
                    {
                        runtime.pending.store(false, Ordering::Release);
                        return;
                    }
                }
            } else {
                interval = NEAR;
            }
        }
        let control = runtime.control.lock().unwrap();
        if control.quit {
            return;
        }
        if control.generation == generation {
            drop(runtime.wake.wait_timeout(control, interval).unwrap());
        }
    }
}

fn show(app: &tauri::AppHandle, sample: Sample, left: bool) -> Result<(), String> {
    let window = app.get_webview_window(WINDOW).ok_or("AI 浮窗尚未就绪")?;
    let monitor = app
        .monitor_from_point(sample.x as f64, sample.y as f64)
        .map_err(|e| e.to_string())?
        .ok_or("屏幕不可用")?;
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let width = (380.0 * scale).min(area.size.width as f64) as u32;
    let height = (520.0 * scale).min(area.size.height as f64 * 0.8) as u32;
    let x = if left {
        area.position.x
    } else {
        area.position.x + area.size.width as i32 - width as i32
    };
    let y = area.position.y + (area.size.height as i32 - height as i32) / 2;
    #[cfg(windows)]
    let bounds = unsafe {
        use windows_sys::Win32::{
            Foundation::RECT,
            UI::WindowsAndMessaging::{
                GetWindowRect, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE,
                SW_SHOWNOACTIVATE,
            },
        };
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as _;
        // Use the outer HWND rectangle. Setting Tauri's inner size adds the Windows
        // non-client frame and can place the right edge beyond the work area.
        if SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            width as i32,
            height as i32,
            SWP_NOACTIVATE,
        ) == 0
        {
            return Err("无法定位 AI 浮窗".into());
        }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return Err("无法读取 AI 浮窗位置".into());
        }
        // Moving to another DPI may have applied a suggested size synchronously.
        if rect.left != x
            || rect.top != y
            || rect.right - rect.left != width as i32
            || rect.bottom - rect.top != height as i32
        {
            if SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                x,
                y,
                width as i32,
                height as i32,
                SWP_NOACTIVATE,
            ) == 0
            {
                return Err("无法调整 AI 浮窗尺寸".into());
            }
        }
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return Err("无法读取 AI 浮窗位置".into());
        }
        Rect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    };
    #[cfg(not(windows))]
    let bounds = {
        window
            .set_size(tauri::PhysicalSize::new(width, height))
            .map_err(|e| e.to_string())?;
        window
            .set_position(tauri::PhysicalPosition::new(x, y))
            .map_err(|e| e.to_string())?;
        window.show().map_err(|e| e.to_string())?;
        Rect {
            left: x,
            top: y,
            right: x + width as i32,
            bottom: y + height as i32,
        }
    };
    app.state::<Arc<Runtime>>().control.lock().unwrap().bounds = Some(bounds);
    window
        .emit("devhub:ai-edge-visibility", true)
        .map_err(|e| e.to_string())
}
pub fn hide(app: &tauri::AppHandle) -> Result<(), String> {
    set_hidden(app, true)
}
fn set_hidden(app: &tauri::AppHandle, suppress: bool) -> Result<(), String> {
    let window = app.get_webview_window(WINDOW).ok_or("AI 浮窗尚未就绪")?;
    // Pair the native non-activating show with a native hide. Tao's cached
    // visibility remains false after ShowWindow(SW_SHOWNOACTIVATE).
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
        ShowWindow(window.hwnd().map_err(|e| e.to_string())?.0 as _, SW_HIDE);
    }
    #[cfg(not(windows))]
    window.hide().map_err(|e| e.to_string())?;
    let runtime = app.state::<Arc<Runtime>>();
    {
        let mut c = runtime.control.lock().unwrap();
        c.bounds = None;
        c.suppressed = suppress;
    }
    window
        .emit("devhub:ai-edge-visibility", false)
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn ai_edge_hide(app: tauri::AppHandle) -> Result<(), String> {
    hide(&app)
}
#[tauri::command]
pub fn ai_edge_open_manager(app: tauri::AppHandle) -> Result<(), String> {
    hide(&app)?;
    crate::launcher::launcher_open_mode(app, "ai-configs".into(), None)
}
#[tauri::command]
pub async fn ai_edge_connections() -> Result<Vec<crate::ai_connections::Summary>, String> {
    let tools = commands::get_settings().ai_config_tools;
    tauri::async_runtime::spawn_blocking(move || crate::ai_connections::summaries(&tools))
        .await
        .map_err(|_| "读取 AI 配置失败".into())
}

#[derive(Default)]
struct NativeSampler {
    cached: Option<(isize, Instant, Rect)>,
}
impl NativeSampler {
    #[cfg(windows)]
    fn sample(&mut self, left: bool) -> Option<Sample> {
        use windows_sys::Win32::{
            Foundation::POINT,
            Graphics::Gdi::{
                GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONULL,
            },
            UI::{
                Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON},
                WindowsAndMessaging::GetCursorPos,
            },
        };
        unsafe {
            let mut point = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut point) == 0 {
                return None;
            }
            let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONULL);
            if monitor.is_null() {
                return None;
            }
            if !self.cached.is_some_and(|(id, at, _)| {
                id == monitor as isize && at.elapsed() < Duration::from_secs(2)
            }) {
                let mut info: MONITORINFO = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(monitor, &mut info) == 0 {
                    return None;
                }
                let r = info.rcMonitor;
                self.cached = Some((
                    monitor as isize,
                    Instant::now(),
                    Rect {
                        left: r.left,
                        top: r.top,
                        right: r.right,
                        bottom: r.bottom,
                    },
                ));
            }
            let screen = self.cached?.2;
            let exposed = MonitorFromPoint(
                POINT {
                    x: if left { screen.left - 1 } else { screen.right },
                    y: point.y,
                },
                MONITOR_DEFAULTTONULL,
            )
            .is_null();
            Some(Sample {
                x: point.x,
                y: point.y,
                screen,
                exposed,
                dragging: GetAsyncKeyState(VK_LBUTTON as i32) < 0
                    || GetAsyncKeyState(VK_RBUTTON as i32) < 0,
            })
        }
    }
    #[cfg(not(windows))]
    fn sample(&mut self, _: bool) -> Option<Sample> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(x: i32, y: i32) -> Sample {
        Sample {
            x,
            y,
            screen: Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            exposed: true,
            dragging: false,
        }
    }
    #[test]
    fn adaptive_sampling_and_dwell_require_continuous_edge_hover() {
        let now = Instant::now();
        let mut d = Detector::default();
        assert_eq!(
            d.step(now, sample(500, 500), false, None, false),
            (None, FAR)
        );
        assert_eq!(
            d.step(now, sample(1900, 500), false, None, false),
            (None, NEAR)
        );
        assert_eq!(d.step(now, sample(1919, 500), false, None, false).0, None);
        assert_eq!(
            d.step(now + DWELL, sample(1919, 500), false, None, false).0,
            Some(Action::Show)
        );
        d.step(now, sample(1919, 500), false, None, false);
        d.step(now + NEAR, sample(1800, 500), false, None, false);
        assert_eq!(
            d.step(now + DWELL, sample(1919, 500), false, None, false).0,
            None
        );
    }
    #[test]
    fn leave_delay_allows_reentry_and_manual_hide_suppresses_reopen() {
        let now = Instant::now();
        let mut d = Detector::default();
        let bounds = Some(Rect {
            left: 1540,
            top: 200,
            right: 1920,
            bottom: 800,
        });
        d.step(now, sample(500, 500), false, bounds, false);
        assert_eq!(
            d.step(now + LEAVE, sample(1600, 500), false, bounds, false)
                .0,
            None
        );
        d.step(now + LEAVE, sample(500, 500), false, bounds, false);
        assert_eq!(
            d.step(now + LEAVE * 2, sample(500, 500), false, bounds, false)
                .0,
            Some(Action::Hide)
        );
        assert_eq!(
            d.step(now + LEAVE * 3, sample(1919, 500), false, None, true)
                .0,
            None
        );
    }
    #[test]
    fn seams_corners_drags_and_negative_monitor_coordinates() {
        assert!(!Sample {
            exposed: false,
            ..sample(1919, 500)
        }
        .trigger(false));
        assert!(!sample(1919, 20).trigger(false));
        assert!(!Sample {
            dragging: true,
            ..sample(1919, 500)
        }
        .trigger(false));
        let s = Sample {
            x: -1920,
            screen: Rect {
                left: -1920,
                top: 0,
                right: 0,
                bottom: 1080,
            },
            ..sample(0, 500)
        };
        assert!(s.trigger(true));
        assert!(!s.trigger(false));
        let mut settings = Settings::default();
        assert!(active(&settings));
        settings.ai_config_tools.clear();
        assert!(!active(&settings));
    }

    /// Isolated native window test. Does not initialize application settings, tray or services.
    #[cfg(windows)]
    #[test]
    #[ignore = "moves and restores the real cursor; run separately with --ignored --test-threads=1"]
    fn native_window_hover_focus_hide_and_disable() {
        use windows_sys::Win32::{
            Foundation::POINT,
            UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, SetCursorPos},
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let app = tauri::Builder::default().any_thread().setup(move |app| {
            setup(app.handle(), &Settings::default())?;
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                struct Restore(POINT);
                impl Drop for Restore { fn drop(&mut self) { unsafe { SetCursorPos(self.0.x, self.0.y); } } }
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut original = POINT { x: 0, y: 0 }; unsafe { assert_ne!(GetCursorPos(&mut original), 0); }
                    let _restore = Restore(original);
                    let monitor = handle.available_monitors().unwrap().into_iter().max_by_key(|m| m.position().x + m.size().width as i32).unwrap();
                    let edge_x = monitor.position().x + monitor.size().width as i32 - 1;
                    let middle_y = monitor.position().y + monitor.size().height as i32 / 2;
                    let outside_x = monitor.position().x + 10;
                    let outside_y = monitor.position().y + 10;
                    unsafe { SetCursorPos(outside_x, outside_y); }
                    let window = handle.get_webview_window(WINDOW).unwrap();
                    assert!(!window.is_visible().unwrap());
                    std::thread::sleep(Duration::from_millis(250));
                    let runtime = handle.state::<Arc<Runtime>>();
                    let count_before = runtime.samples.load(Ordering::Relaxed);
                    let cpu = || unsafe {
                        use windows_sys::Win32::{Foundation::FILETIME, System::Threading::{GetCurrentProcess, GetProcessTimes}};
                        let mut times: [FILETIME; 4] = std::mem::zeroed();
                        let p = times.as_mut_ptr();
                        assert_ne!(GetProcessTimes(GetCurrentProcess(), p, p.add(1), p.add(2), p.add(3)), 0);
                        let ticks = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
                        ticks(times[2]) + ticks(times[3])
                    };
                    let cpu_before = cpu();
                    std::thread::sleep(Duration::from_secs(3));
                    let samples = runtime.samples.load(Ordering::Relaxed) - count_before;
                    println!("Idle 3s: cursor samples={samples}, host CPU time={:.3}ms", (cpu() - cpu_before) as f64 / 10_000.0);
                    assert!((10..=18).contains(&samples), "far cursor sampling should be about 5 Hz");
                    let foreground = unsafe { GetForegroundWindow() };
                    let show_started = Instant::now();
                    unsafe { SetCursorPos(edge_x, middle_y); }
                    let wait_visible = |expected| {
                        let start = Instant::now();
                        while window.is_visible().unwrap() != expected {
                            if start.elapsed() >= Duration::from_secs(4) {
                                let runtime = handle.state::<Arc<Runtime>>();
                                let c = runtime.control.lock().unwrap();
                                let s = NativeSampler::default().sample(false).unwrap();
                                println!("Timeout: enabled={}, bounds={:?}, pending={}, pointer=({},{}), dragging={}", c.enabled, c.bounds, runtime.pending.load(Ordering::Relaxed), s.x, s.y, s.dragging);
                            }
                            assert!(start.elapsed() < Duration::from_secs(4), "window visibility did not become {expected}");
                            std::thread::sleep(NEAR);
                        }
                    };
                    wait_visible(true);
                    println!("Hover to shown: {}ms", show_started.elapsed().as_millis());
                    assert_eq!(unsafe { GetForegroundWindow() }, foreground, "hover must not steal foreground focus");
                    let position = window.outer_position().unwrap(); let size = window.outer_size().unwrap();
                    let area = monitor.work_area();
                    println!("Native window: position={position:?}, outer={size:?}, work_area={area:?}, scale={}", monitor.scale_factor());
                    assert!(position.x >= area.position.x && position.y >= area.position.y);
                    assert!(position.x + size.width as i32 <= area.position.x + area.size.width as i32);
                    unsafe { SetCursorPos(position.x + size.width as i32 / 2, position.y + size.height as i32 / 2); }
                    std::thread::sleep(LEAVE + FAR); assert!(window.is_visible().unwrap());
                    let hide_started = Instant::now();
                    unsafe { SetCursorPos(outside_x, outside_y); }
                    wait_visible(false);
                    println!("Leave to hidden: {}ms", hide_started.elapsed().as_millis());
                    let runtime = handle.state::<Arc<Runtime>>();
                    { let mut c = runtime.control.lock().unwrap(); c.enabled = false; c.generation += 1; }
                    runtime.wake.notify_all();
                    std::thread::sleep(FAR);
                    let disabled_samples = runtime.samples.load(Ordering::Relaxed);
                    unsafe { SetCursorPos(edge_x, middle_y); }
                    std::thread::sleep(LEAVE + DWELL); assert!(!window.is_visible().unwrap());
                    assert_eq!(runtime.samples.load(Ordering::Relaxed), disabled_samples, "disabled panel must not poll the cursor");
                    { let mut c = runtime.control.lock().unwrap(); c.enabled = true; c.generation += 1; }
                    runtime.wake.notify_all(); wait_visible(true);
                    println!("Native checks passed: hidden startup, edge hover, no focus steal, bounds, pointer retention, delayed hide, disabled/re-enabled detection");
                }));
                stop(&handle);
                let _ = tx.send(result.map_err(|_| "native window assertion failed"));
                handle.exit(0);
            });
            Ok(())
        }).build(tauri::generate_context!()).unwrap();
        app.run_return(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                stop(app);
            }
        });
        rx.recv_timeout(Duration::from_secs(30)).unwrap().unwrap();
    }
}
