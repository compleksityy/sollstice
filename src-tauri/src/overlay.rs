//! Dynamic Island overlay window: geometry, positioning, tray and startup.
//!
//! The island lives in its own transparent, decoration-less, non-focusable,
//! always-on-top Tauri window (`overlay`). This module owns everything that
//! must talk to Windows: choosing the monitor, converting logical sizes to
//! physical pixels for mixed-DPI setups, anchoring the window per the user's
//! position preset, showing/hiding the main window, the tray icon and the
//! Windows startup entry.

use crate::models::{IslandMonitor, OverlayGeometry};
use crate::settings::{OverlaySettings, Settings};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

#[derive(Debug, Clone)]
struct ViewState {
    view: String,
    height: f64,
    visible: bool,
}

static VIEW: Mutex<ViewState> = Mutex::new(ViewState {
    view: String::new(),
    height: 0.0,
    visible: false,
});

fn view_state() -> std::sync::MutexGuard<'static, ViewState> {
    VIEW.lock().unwrap_or_else(|p| p.into_inner())
}

/// Last foreground-fullscreen state seen by the watcher thread.
static FOREGROUND_FULLSCREEN: AtomicBool = AtomicBool::new(false);
static FULLSCREEN_WATCHER_STARTED: AtomicBool = AtomicBool::new(false);

/// True when a window rectangle covers its whole monitor (1 px tolerance for
/// window borders). Pure helper so the comparison can be unit-tested.
pub fn rect_covers_monitor(win: (i32, i32, i32, i32), monitor: (i32, i32, i32, i32)) -> bool {
    let (left, top, right, bottom) = win;
    let (mon_left, mon_top, mon_right, mon_bottom) = monitor;
    left <= mon_left + 1 && top <= mon_top + 1 && right >= mon_right - 1 && bottom >= mon_bottom - 1
}

/// Decide whether a foreground window is a fullscreen app from its visible
/// rectangle and window style.
///
/// `is_zoomed` is `IsZoomed(hwnd)`; `has_frame` is true when the window has a
/// caption or a resize frame (an ordinary overlapped window). Some Windows 10
/// builds report screen-sized DWM frame bounds for a maximised framed window
/// (for example when the taskbar is set to hide automatically), so such a
/// window never counts as fullscreen. A borderless fullscreen window or a
/// maximised popup (no caption, no resize frame) still does.
pub fn fullscreen_window(
    is_zoomed: bool,
    has_frame: bool,
    win: (i32, i32, i32, i32),
    monitor: (i32, i32, i32, i32),
) -> bool {
    rect_covers_monitor(win, monitor) && !(is_zoomed && has_frame)
}

/// True when the window in front covers its entire monitor: a fullscreen game,
/// video player, presentation or borderless full-screen app.
///
/// A normal maximised window stops above the taskbar (or is excluded by
/// `fullscreen_window` even when the taskbar hides automatically) and does not
/// count. The desktop, wallpaper host and taskbar always cover the monitor and
/// are ignored.
#[cfg(windows)]
pub fn foreground_is_fullscreen() -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, IsIconic,
        IsWindowVisible, IsZoomed, GWL_STYLE, WS_CAPTION, WS_THICKFRAME,
    };

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return false;
        }
        // The desktop, wallpaper host and taskbar always cover the monitor;
        // they are not fullscreen applications.
        let mut class_buf = [0u16; 64];
        let len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if len > 0 {
            let class = String::from_utf16_lossy(&class_buf[..len as usize]);
            if matches!(
                class.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return false;
            }
        }
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if hmon.is_null() {
            return false;
        }
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut info) == 0 {
            return false;
        }
        // Prefer the visible frame (DWM frame bounds). On Windows 10/11 a
        // maximised window's raw rectangle extends past the screen edge, so
        // GetWindowRect alone would wrongly look fullscreen.
        let zoomed = IsZoomed(hwnd) != 0;
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let has_frame = style & (WS_CAPTION | WS_THICKFRAME) != 0;
        let mut frame = RECT::default();
        let dwm_ok = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            &mut frame as *mut RECT as *mut std::ffi::c_void,
            std::mem::size_of::<RECT>() as u32,
        ) == 0;
        if !dwm_ok {
            if zoomed {
                return false;
            }
            if GetWindowRect(hwnd, &mut frame) == 0 {
                return false;
            }
        }
        let mon = info.rcMonitor;
        fullscreen_window(
            zoomed,
            has_frame,
            (frame.left, frame.top, frame.right, frame.bottom),
            (mon.left, mon.top, mon.right, mon.bottom),
        )
    }
}

#[cfg(not(windows))]
pub fn foreground_is_fullscreen() -> bool {
    false
}

/// True when the last watcher poll saw a fullscreen window in front.
pub fn foreground_fullscreen() -> bool {
    FOREGROUND_FULLSCREEN.load(Ordering::SeqCst)
}

fn overlay_emit<T: serde::Serialize + Clone>(app: &AppHandle, event: &str, payload: T) {
    if let Some(window) = overlay_window(app) {
        let _ = window.emit(event, payload);
    }
}

/// Ask the island frontend to bring the collapsed opener back even though a
/// fullscreen window is in front (the user asked for it from the tray or from
/// Settings).
pub fn reveal_island_opener(app: &AppHandle) {
    overlay_emit(app, "island:reveal", ());
}

/// Watch the foreground window and tell the island when a fullscreen app comes
/// to the front or leaves, so the collapsed opener can step aside.
fn start_fullscreen_watch(app: &AppHandle) {
    // Correct the state before the first show so the opener is not flashed
    // over a fullscreen window at start-up.
    FOREGROUND_FULLSCREEN.store(foreground_is_fullscreen(), Ordering::SeqCst);
    if FULLSCREEN_WATCHER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let now = foreground_is_fullscreen();
        if now != FOREGROUND_FULLSCREEN.swap(now, Ordering::SeqCst) {
            crate::logging::info("overlay", format!("Foreground fullscreen: {now}"));
            overlay_emit(&app, "island:fullscreen", now);
        }
    });
}

/// Edge margin (logical pixels) between the island and the work area edge.
pub const EDGE_MARGIN: f64 = 8.0;

pub fn collapsed_size(preset: &str) -> (f64, f64) {
    match preset {
        "compact" => (58.0, 40.0),
        "large" => (88.0, 58.0),
        _ => (70.0, 46.0),
    }
}

pub fn expanded_width(preset: &str, view: &str) -> f64 {
    let base = match preset {
        "compact" => 420.0,
        "large" => 540.0,
        _ => 470.0,
    };
    if view == "history" {
        base + 90.0
    } else {
        base
    }
}

/// Compute the physical position for a window of `w`×`h` physical pixels on a
/// monitor with the given origin/size/scale. Pure function, unit-tested.
#[allow(clippy::too_many_arguments)]
pub fn compute_position(
    position: &str,
    monitor_x: i32,
    monitor_y: i32,
    monitor_w: i32,
    monitor_h: i32,
    w: i32,
    h: i32,
    scale: f64,
) -> (i32, i32) {
    let margin = (EDGE_MARGIN * scale).round() as i32;
    let center_x = monitor_x + ((monitor_w - w) / 2).max(0);
    let center_y = monitor_y + ((monitor_h - h) / 2).max(0);
    let left = monitor_x + margin;
    let right = monitor_x + monitor_w - w - margin;
    let top = monitor_y + margin;
    let bottom = monitor_y + monitor_h - h - margin;
    let (x, y) = match position {
        "top-left" => (left, top),
        "top-right" => (right, top),
        "bottom-center" => (center_x, bottom),
        "bottom-left" => (left, bottom),
        "bottom-right" => (right, bottom),
        "center" => (center_x, center_y),
        _ => (center_x, top),
    };
    let clamp_x = |v: i32| v.clamp(monitor_x, (monitor_x + monitor_w - w).max(monitor_x));
    let clamp_y = |v: i32| v.clamp(monitor_y, (monitor_y + monitor_h - h).max(monitor_y));
    (clamp_x(x), clamp_y(y))
}

fn overlay_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("overlay")
}

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

/// Pick the monitor for the island using the user's preference.
fn pick_monitor(app: &AppHandle, prefs: &OverlaySettings) -> Option<tauri::Monitor> {
    let primary = app.primary_monitor().ok().flatten();
    let monitors = app.available_monitors().unwrap_or_default();
    match prefs.monitor.as_str() {
        "cursor" => {
            if let Ok(pos) = app.cursor_position() {
                if let Ok(Some(m)) = app.monitor_from_point(pos.x, pos.y) {
                    return Some(m);
                }
            }
            primary.or_else(|| monitors.into_iter().next())
        }
        "primary" => primary.or_else(|| monitors.into_iter().next()),
        other => {
            if let Ok(index) = other.parse::<usize>() {
                if let Some(m) = monitors.get(index) {
                    return Some(m.clone());
                }
            }
            if let Some(m) = monitors
                .iter()
                .find(|m| m.name().map(|name| name == other).unwrap_or(false))
            {
                return Some(m.clone());
            }
            primary.or_else(|| monitors.into_iter().next())
        }
    }
}

fn monitor_label(index: usize, m: &tauri::Monitor, primary: bool) -> String {
    let sz = m.size();
    format!(
        "Display {} — {}×{}{}",
        index + 1,
        sz.width,
        sz.height,
        if primary { " (primary)" } else { "" }
    )
}

fn is_primary(m: &tauri::Monitor, primary: &Option<tauri::Monitor>) -> bool {
    match primary {
        Some(p) => p.position() == m.position() && p.size() == m.size(),
        None => false,
    }
}

pub fn list_monitors(app: &AppHandle) -> Vec<IslandMonitor> {
    let primary = app.primary_monitor().ok().flatten();
    let monitors = app.available_monitors().unwrap_or_default();
    let mut out = Vec::new();
    for (index, m) in monitors.iter().enumerate() {
        let pos = m.position();
        let sz = m.size();
        let primary_flag = is_primary(m, &primary);
        out.push(IslandMonitor {
            index,
            name: m
                .name()
                .cloned()
                .unwrap_or_else(|| format!("Display {}", index + 1)),
            label: monitor_label(index, m, primary_flag),
            width: sz.width,
            height: sz.height,
            x: pos.x,
            y: pos.y,
            scale_factor: m.scale_factor(),
            primary: primary_flag,
        });
    }
    if let Some(p) = &out.iter().find(|m| m.primary) {
        let _ = p;
    } else if let Some(first) = out.first_mut() {
        first.primary = true;
        first.label = first.label.replace(" (primary)", "") + " (primary)";
    }
    out
}

struct ScreenInfo {
    name: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    scale: f64,
}

fn screen_for(app: &AppHandle, prefs: &OverlaySettings) -> ScreenInfo {
    match pick_monitor(app, prefs) {
        Some(m) => {
            let pos = m.position();
            let sz = m.size();
            ScreenInfo {
                name: m.name().cloned().unwrap_or_else(|| "Display".into()),
                x: pos.x,
                y: pos.y,
                w: sz.width as i32,
                h: sz.height as i32,
                scale: m.scale_factor().max(0.5),
            }
        }
        None => ScreenInfo {
            name: "Display".into(),
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
            scale: 1.0,
        },
    }
}

fn base_geometry(
    app: &AppHandle,
    prefs: &OverlaySettings,
    view: &str,
    desired_height: f64,
    visible: bool,
) -> OverlayGeometry {
    let screen = screen_for(app, prefs);
    let scale = screen.scale;
    let mx = screen.x;
    let my = screen.y;
    let mw = screen.w;
    let mh = screen.h;
    let monitor_logical_w = mw as f64 / scale;
    let monitor_logical_h = mh as f64 / scale;
    let margin_logical = EDGE_MARGIN * 2.0;

    let (logical_w, logical_h) = if view == "collapsed" {
        let (w, h) = collapsed_size(&prefs.size);
        (
            w.min(monitor_logical_w - margin_logical),
            h.min(monitor_logical_h - margin_logical),
        )
    } else {
        let max_w = (monitor_logical_w - margin_logical).max(160.0);
        let max_h = (monitor_logical_h - margin_logical).max(120.0);
        let w = expanded_width(&prefs.size, view).min(max_w);
        let default_h = if view == "history" { 420.0 } else { 236.0 };
        let h = if desired_height > 0.0 {
            desired_height
        } else {
            default_h
        }
        .clamp(96.0_f64.min(max_h), max_h);
        (w.max(180.0_f64.min(max_w)), h)
    };

    let w = (logical_w * scale).round().max(1.0) as i32;
    let h = (logical_h * scale).round().max(1.0) as i32;
    let (x, y) = compute_position(&prefs.position, mx, my, mw, mh, w, h, scale);
    OverlayGeometry {
        view: view.to_string(),
        x,
        y,
        width: w,
        height: h,
        logical_width: (w as f64 / scale).round(),
        logical_height: (h as f64 / scale).round(),
        scale_factor: scale,
        monitor: screen.name.clone(),
        monitor_width: mw,
        monitor_height: mh,
        monitor_x: mx,
        monitor_y: my,
        visible,
    }
}

fn apply_geometry(window: &WebviewWindow, geo: &OverlayGeometry, always_on_top: bool) {
    let _ = window.set_size(PhysicalSize::new(geo.width as u32, geo.height as u32));
    let _ = window.set_position(PhysicalPosition::new(geo.x, geo.y));
    let _ = window.set_always_on_top(always_on_top);
}

fn hide_geometry(prefs: &OverlaySettings, app: &AppHandle, view: &str) -> OverlayGeometry {
    base_geometry(app, prefs, view, 0.0, false)
}

/// Reposition and restyle the overlay after a settings change. If the island
/// is switched off, the island is hidden and the main window is shown so the
/// user still has an interface (and the tray stays available).
pub fn apply_config(app: &AppHandle, settings: &Settings) {
    let prefs = &settings.overlay;
    let Some(window) = overlay_window(app) else {
        return;
    };
    if !prefs.enabled {
        let _ = window.hide();
        let mut state = view_state();
        state.visible = false;
        drop(state);
        if settings.general.onboarding_complete {
            show_main(app);
        }
        return;
    }
    let (view, height, visible) = {
        let mut state = view_state();
        let view = if state.view.is_empty() {
            "collapsed".to_string()
        } else {
            state.view.clone()
        };
        let height = if view == "collapsed" {
            0.0
        } else {
            state.height
        };
        // Re-enabling the island (or launching again) must actually show the
        // window again; repositioning an already hidden window is not enough.
        if settings.general.onboarding_complete {
            state.visible = true;
        }
        (view, height, state.visible)
    };
    let geo = base_geometry(app, prefs, &view, height, visible);
    apply_geometry(&window, &geo, prefs.always_on_top);
    // The collapsed opener stays out of the way while a fullscreen window is
    // in front; the island frontend fades it out and calls back to hide it.
    if visible && !(view == "collapsed" && foreground_fullscreen()) {
        let _ = window.show();
    }
}

/// Bring the running instance forward when Sollstice is launched a second time
/// (for example when the autostart copy is already running in the tray).
pub fn focus_existing(app: &AppHandle) {
    let settings = app.state::<crate::state::AppState>().settings();
    if settings.overlay.enabled {
        apply_config(app, &settings);
    }
    show_main(app);
}

/// Show, hide or resize the island to a named view. The frontend requests an
/// expanded view with its desired content height in logical pixels; Rust owns
/// the final size, monitor choice and anchoring.
pub fn set_view(
    app: &AppHandle,
    prefs: &OverlaySettings,
    view: &str,
    desired_height: Option<f64>,
    show: bool,
) -> OverlayGeometry {
    let view = match view {
        "expanded" | "history" | "collapsed" | "hidden" => view,
        _ => "collapsed",
    };
    let Some(window) = overlay_window(app) else {
        return hide_geometry(prefs, app, view);
    };
    if view == "hidden" {
        let _ = window.hide();
        let mut state = view_state();
        state.view = "collapsed".into();
        state.height = 0.0;
        state.visible = false;
        let geo = hide_geometry(prefs, app, "collapsed");
        return geo;
    }
    {
        let mut state = view_state();
        state.view = view.to_string();
        state.height = if view == "collapsed" {
            0.0
        } else {
            desired_height.unwrap_or(0.0)
        };
    }
    let (height, visible_now) = {
        let mut state = view_state();
        let height = state.height;
        if prefs.enabled && show {
            state.visible = true;
        }
        (height, state.visible)
    };
    let geo = base_geometry(app, prefs, view, height, visible_now && prefs.enabled);
    apply_geometry(&window, &geo, prefs.always_on_top);
    if prefs.enabled && show {
        let _ = window.show();
    }
    geo
}

/// Called once during app setup, after state and shortcuts are installed.
pub fn init(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    if let Some(window) = overlay_window(app) {
        let _ = window.set_always_on_top(settings.overlay.always_on_top);
        let _ = window.hide();
    }
    build_tray(app)?;
    // Earlier builds registered their startup entry under the old product name
    // (pointing at the removed `sitem.exe`). Remove it, then write the current
    // entry below when launch at startup is on.
    remove_legacy_autostart();
    start_fullscreen_watch(app);
    if settings.overlay.launch_at_startup {
        if let Err(e) = sync_autostart(app, true) {
            crate::logging::warn("app", format!("Could not enable startup launch: {e}"));
        }
    }
    {
        let mut state = view_state();
        state.view = "collapsed".into();
        state.height = 0.0;
        state.visible = false;
    }
    if settings.general.onboarding_complete {
        // While a fullscreen window is in front the opener starts hidden; the
        // island frontend shows it as soon as fullscreen ends.
        if settings.overlay.enabled && !foreground_fullscreen() {
            set_view(app, &settings.overlay, "collapsed", None, true);
        }
        if settings.overlay.startup_view == "full" {
            show_main(app);
        }
    } else {
        // First run (or an unfinished onboarding): the setup window must show.
        show_main(app);
    }
    Ok(())
}

/// Show the collapsed island after onboarding finishes.
pub fn onboarding_finished(app: &AppHandle, settings: &Settings) {
    if settings.overlay.enabled {
        if !foreground_fullscreen() {
            set_view(app, &settings.overlay, "collapsed", None, true);
        }
        if settings.overlay.startup_view == "full" {
            show_main(app);
        }
    }
}

pub fn show_island(app: &AppHandle) {
    let settings = app.state::<crate::state::AppState>().settings();
    if !settings.overlay.enabled {
        show_main(app);
        return;
    }
    let (view, height) = {
        let mut state = view_state();
        let view = if state.view.is_empty() {
            "collapsed".to_string()
        } else {
            state.view.clone()
        };
        if view == "collapsed" {
            state.visible = true;
        }
        (view, state.height)
    };
    let _ = set_view(
        app,
        &settings.overlay,
        &view,
        if height > 0.0 { Some(height) } else { None },
        true,
    );
    if view == "collapsed" && foreground_fullscreen() {
        // Opened from the tray while a fullscreen app is in front: bring the
        // opener back on purpose instead of letting fullscreen hiding win.
        reveal_island_opener(app);
    }
}

pub fn show_main(app: &AppHandle) {
    if let Some(window) = main_window(app) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn hide_main(app: &AppHandle) {
    if let Some(window) = main_window(app) {
        let _ = window.hide();
    }
}

pub fn main_is_visible(app: &AppHandle) -> bool {
    main_window(app)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

pub fn quit(app: &AppHandle) {
    crate::logging::info("app", "Quit requested");
    tauri::Manager::state::<crate::AppState>(app).shutdown_blocking();
    app.exit(0);
}

/// Delete the startup value that older builds wrote under the previous product
/// name (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Sitem`). It
/// points at a file that no longer exists and would otherwise stay forever.
#[cfg(windows)]
fn remove_legacy_autostart() {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY_CURRENT_USER, KEY_SET_VALUE,
    };
    const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const LEGACY_VALUE: &str = "Sitem";
    let key: Vec<u16> = RUN_KEY.encode_utf16().chain(std::iter::once(0)).collect();
    let value: Vec<u16> = LEGACY_VALUE
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut handle = std::ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut handle,
        ) == 0
        {
            if RegDeleteValueW(handle, value.as_ptr()) == 0 {
                crate::logging::info("app", "Removed the older startup entry (Sitem).");
            }
            RegCloseKey(handle);
        }
    }
}

#[cfg(not(windows))]
fn remove_legacy_autostart() {}

/// Create or update the Windows startup entry. Returns an error string the
/// settings UI can show when Windows refuses the registry change.
pub fn sync_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use tauri_plugin_autostart::ManagerExt;
        let launcher = app.autolaunch();
        if enabled {
            launcher
                .enable()
                .map_err(|e| format!("Windows did not accept the startup entry: {e}"))
        } else {
            launcher
                .disable()
                .map_err(|e| format!("Windows did not remove the startup entry: {e}"))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, enabled);
        Err("Launch at startup is supported on Windows only.".into())
    }
}

fn build_tray(app: &AppHandle) -> Result<(), String> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let show_island_item = MenuItem::with_id(
        app,
        "tray_island",
        "Show Sollstice Island",
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let open_item = MenuItem::with_id(app, "tray_open", "Open Sollstice", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let quit_item = MenuItem::with_id(app, "tray_quit", "Quit Sollstice", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let sep = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let menu = Menu::with_items(app, &[&show_island_item, &open_item, &sep, &quit_item])
        .map_err(|e| e.to_string())?;

    let mut builder = TrayIconBuilder::with_id("sollstice-tray")
        .tooltip("Sollstice")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "tray_island" => show_island(app),
            "tray_open" => show_main(app),
            "tray_quit" => {
                crate::logging::info("app", "Quit requested from the tray menu");
                tauri::Manager::state::<crate::AppState>(app).shutdown_blocking();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_island(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_center_places_island_at_top_edge() {
        let (x, y) = compute_position("top-center", 0, 0, 1920, 1080, 70, 46, 1.0);
        assert_eq!(x, (1920 - 70) / 2);
        assert_eq!(y, 8);
    }

    #[test]
    fn presets_anchor_to_every_corner_and_center() {
        let (x, y) = compute_position("top-left", 0, 0, 1920, 1080, 100, 50, 1.0);
        assert_eq!((x, y), (8, 8));
        let (x, y) = compute_position("top-right", 0, 0, 1920, 1080, 100, 50, 1.0);
        assert_eq!((x, y), (1920 - 100 - 8, 8));
        let (x, y) = compute_position("bottom-center", 0, 0, 1920, 1080, 100, 50, 1.0);
        assert_eq!((x, y), ((1920 - 100) / 2, 1080 - 50 - 8));
        let (x, y) = compute_position("bottom-left", 0, 0, 1920, 1080, 100, 50, 1.0);
        assert_eq!((x, y), (8, 1080 - 50 - 8));
        let (x, y) = compute_position("bottom-right", 0, 0, 1920, 1080, 100, 50, 1.0);
        assert_eq!((x, y), (1920 - 100 - 8, 1080 - 50 - 8));
        let (x, y) = compute_position("center", 0, 0, 1920, 1080, 100, 50, 1.0);
        assert_eq!((x, y), ((1920 - 100) / 2, (1080 - 50) / 2));
    }

    #[test]
    fn secondary_monitor_and_negative_origins_are_respected() {
        // A monitor to the left of the primary one has a negative origin.
        let (x, y) = compute_position("top-center", -1920, 0, 1920, 1080, 70, 46, 1.0);
        assert_eq!(x, -1920 + (1920 - 70) / 2);
        assert_eq!(y, 8);
        // A monitor below the primary one.
        let (x, y) = compute_position("top-center", 0, 1080, 2560, 1440, 70, 46, 1.0);
        assert_eq!(x, (2560 - 70) / 2);
        assert_eq!(y, 1080 + 8);
    }

    #[test]
    fn high_dpi_and_small_screens_stay_inside_the_monitor() {
        let (x, y) = compute_position("top-center", 0, 0, 2560, 1600, 140, 92, 2.0);
        assert_eq!(x, (2560 - 140) / 2);
        assert_eq!(y, 16);
        // Tiny screen: the window is wider than the monitor, so it clamps to the origin.
        let (x, y) = compute_position("top-center", 0, 0, 64, 48, 140, 92, 1.0);
        assert_eq!((x, y), (0, 0));
    }

    #[test]
    fn size_presets_scale_with_the_ui_setting() {
        let (w, h) = collapsed_size("compact");
        assert!(w < collapsed_size("standard").0);
        assert!(collapsed_size("standard").0 < collapsed_size("large").0);
        assert!(h > 0.0);
        assert!(expanded_width("standard", "history") > expanded_width("standard", "expanded"));
        assert!(expanded_width("large", "expanded") > expanded_width("compact", "expanded"));
    }

    #[test]
    fn fullscreen_detection_needs_the_whole_monitor() {
        let monitor = (0, 0, 1920, 1080);
        // Exact fullscreen and a borderless window with a 1 px overshoot.
        assert!(rect_covers_monitor((0, 0, 1920, 1080), monitor));
        assert!(rect_covers_monitor((-1, 0, 1920, 1081), monitor));
        // A window maximised above the taskbar (visible frame stops at 1040).
        assert!(!rect_covers_monitor((0, 0, 1920, 1040), monitor));
        // A normal window and a window on another monitor.
        assert!(!rect_covers_monitor((100, 100, 1300, 900), monitor));
        assert!(!rect_covers_monitor((-1920, 0, 0, 1080), monitor));
        // A secondary monitor to the left (negative origin) is matched too.
        assert!(rect_covers_monitor(
            (-1920, 0, 0, 1080),
            (-1920, 0, 0, 1080)
        ));
    }

    #[test]
    fn maximised_framed_windows_are_not_fullscreen() {
        let monitor = (0, 0, 1920, 1080);
        // A framed window maximised with an auto-hidden taskbar: some Windows
        // 10 builds report screen-sized DWM bounds for it, but it is still a
        // maximised window.
        assert!(!fullscreen_window(true, true, (0, 0, 1920, 1080), monitor));
        // Borderless fullscreen, a maximised popup and a non-maximised framed
        // window (fullscreen video players keep their frame style) all count.
        assert!(fullscreen_window(false, false, (0, 0, 1920, 1080), monitor));
        assert!(fullscreen_window(true, false, (0, 0, 1920, 1080), monitor));
        assert!(fullscreen_window(false, true, (0, 0, 1920, 1080), monitor));
        // Not covering the monitor never counts.
        assert!(!fullscreen_window(
            false,
            false,
            (0, 0, 1920, 1040),
            monitor
        ));
    }
}
