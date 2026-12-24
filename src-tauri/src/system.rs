//! Operating-system integration: screen capture, active-window awareness,
//! mouse/keyboard input and safe file helpers.
//!
//! Screen capture uses `xcap` and is cross-platform. Direct mouse/keyboard
//! control is implemented with Win32 on Windows; other platforms return a clear
//! "not available in this release" error.

use crate::models::{ActiveWindow, CursorPosition, MonitorInfo, OpenWindow, ScreenCapture};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::{SecondsFormat, Utc};
use std::io::Cursor;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

// ---------------------------------------------------------------------------
// Screen capture
// ---------------------------------------------------------------------------

pub struct RawCapture {
    pub image: image::RgbaImage,
    pub monitor_name: String,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
    /// Virtual-screen origin of the captured monitor in physical pixels.
    pub x: i32,
    pub y: i32,
}

pub fn list_monitors() -> Vec<MonitorInfo> {
    match xcap::Monitor::all() {
        Ok(monitors) => monitors
            .into_iter()
            .map(|m| MonitorInfo {
                name: m.friendly_name().unwrap_or_else(|_| "Display".into()),
                x: m.x().unwrap_or(0),
                y: m.y().unwrap_or(0),
                width: m.width().unwrap_or(0),
                height: m.height().unwrap_or(0),
                scale_factor: m.scale_factor().unwrap_or(1.0) as f64,
                primary: m.is_primary().unwrap_or(false),
            })
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn grab_monitor(monitor: xcap::Monitor) -> Result<RawCapture, String> {
    let monitor_name = monitor.friendly_name().unwrap_or_else(|_| "Display".into());
    let scale_factor = monitor.scale_factor().unwrap_or(1.0) as f64;
    let x = monitor.x().unwrap_or(0);
    let y = monitor.y().unwrap_or(0);
    let image = monitor
        .capture_image()
        .map_err(|e| format!("Could not capture the screen: {e}"))?;
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return Err(
            "The screen capture was empty. Check that the display is active and not locked.".into(),
        );
    }
    Ok(RawCapture {
        image,
        monitor_name,
        width,
        height,
        scale_factor,
        x,
        y,
    })
}

/// Capture the primary monitor (or the first monitor if none is marked primary).
pub fn capture_primary_raw() -> Result<RawCapture, String> {
    let mut monitors =
        xcap::Monitor::all().map_err(|e| format!("Screen capture is not available: {e}"))?;
    if monitors.is_empty() {
        return Err("No display was found to capture.".into());
    }
    let primary = monitors
        .iter()
        .position(|m| m.is_primary().unwrap_or(false))
        .unwrap_or(0);
    grab_monitor(monitors.swap_remove(primary))
}

/// Choose which monitor to capture from virtual-screen monitor rectangles and
/// the rectangle of the window the user is working in. Pure, so the logic is
/// unit-tested: the monitor with the largest overlap wins, then the monitor
/// holding the rectangle's centre, then the primary monitor.
fn choose_monitor_index(
    bounds: &[(i32, i32, u32, u32)],
    primary: &[bool],
    rect: Option<(i32, i32, u32, u32)>,
) -> Option<usize> {
    if bounds.is_empty() {
        return None;
    }
    let fallback = primary.iter().position(|&p| p).or(Some(0));
    let Some((rx, ry, rw, rh)) = rect else {
        return fallback;
    };
    if rw == 0 || rh == 0 {
        return fallback;
    }
    // The monitor with the largest overlap wins (a window stretched over two
    // monitors is captured from the one it mostly sits on).
    let mut best: Option<(usize, i64)> = None;
    for (i, &(x, y, w, h)) in bounds.iter().enumerate() {
        let ox = (rx + rw as i32).min(x + w as i32) - rx.max(x);
        let oy = (ry + rh as i32).min(y + h as i32) - ry.max(y);
        if ox > 0 && oy > 0 {
            let area = ox as i64 * oy as i64;
            if best.map(|(_, a)| area > a).unwrap_or(true) {
                best = Some((i, area));
            }
        }
    }
    if let Some((i, _)) = best {
        return Some(i);
    }
    // No overlap (for example a hidden or off-screen window): use the monitor
    // that holds the centre of the rectangle, else the primary monitor.
    let cx = rx + (rw as i32) / 2;
    let cy = ry + (rh as i32) / 2;
    if let Some(i) = bounds
        .iter()
        .position(|&(x, y, w, h)| cx >= x && cx < x + w as i32 && cy >= y && cy < y + h as i32)
    {
        return Some(i);
    }
    fallback
}

/// Capture the monitor that holds the focused window (so the agent sees where
/// the work is happening on a multi-monitor desktop). Falls back to the primary
/// monitor when Sollstice itself has focus or no other window is open.
/// Capture one monitor by index (the order of `list_monitors`). `None` picks
/// the monitor that holds the active window, or the primary display.
pub fn capture_monitor_raw(index: Option<usize>) -> Result<RawCapture, String> {
    let Some(index) = index else {
        return capture_active_monitor_raw();
    };
    let monitors =
        xcap::Monitor::all().map_err(|e| format!("Screen capture is not available: {e}"))?;
    if monitors.is_empty() {
        return Err("No display was found to capture.".into());
    }
    let monitor = monitors
        .into_iter()
        .nth(index)
        .ok_or_else(|| format!("Monitor {index} is not connected."))?;
    grab_monitor(monitor)
}

pub fn capture_active_monitor_raw() -> Result<RawCapture, String> {
    let monitors =
        xcap::Monitor::all().map_err(|e| format!("Screen capture is not available: {e}"))?;
    if monitors.is_empty() {
        return Err("No display was found to capture.".into());
    }
    let bounds: Vec<(i32, i32, u32, u32)> = monitors
        .iter()
        .map(|m| {
            (
                m.x().unwrap_or(0),
                m.y().unwrap_or(0),
                m.width().unwrap_or(0),
                m.height().unwrap_or(0),
            )
        })
        .collect();
    let primary: Vec<bool> = monitors
        .iter()
        .map(|m| m.is_primary().unwrap_or(false))
        .collect();
    let rect = {
        #[cfg(windows)]
        {
            win::foreground_rect().map(|(x, y, w, h)| (x, y, w.max(0) as u32, h.max(0) as u32))
        }
        #[cfg(not(windows))]
        {
            None
        }
    };
    let index = choose_monitor_index(&bounds, &primary, rect).unwrap_or(0);
    let monitor = monitors
        .into_iter()
        .nth(index)
        .ok_or("No display was found to capture.")?;
    grab_monitor(monitor)
}

#[cfg(test)]
mod monitor_tests {
    use super::choose_monitor_index;

    #[test]
    fn picks_the_monitor_under_the_active_window() {
        // Primary 1920x1080 at (0,0); secondary 2560x1440 placed to the left.
        let bounds = [(-2560, 0, 2560, 1440), (0, 0, 1920, 1080)];
        let primary = [false, true];
        // Window on the secondary monitor.
        assert_eq!(
            choose_monitor_index(&bounds, &primary, Some((-2000, 100, 800, 600))),
            Some(0)
        );
        // Window on the primary monitor.
        assert_eq!(
            choose_monitor_index(&bounds, &primary, Some((100, 100, 800, 600))),
            Some(1)
        );
        // No focused window: primary wins.
        assert_eq!(choose_monitor_index(&bounds, &primary, None), Some(1));
        // Window mostly on the secondary monitor, crossing the border.
        assert_eq!(
            choose_monitor_index(&bounds, &primary, Some((-700, 100, 900, 600))),
            Some(0)
        );
        // Window mostly on the primary monitor, crossing the border the other way.
        assert_eq!(
            choose_monitor_index(&bounds, &primary, Some((-300, 100, 900, 600))),
            Some(1)
        );
        // Completely off every monitor: the primary monitor is captured.
        assert_eq!(
            choose_monitor_index(&bounds, &primary, Some((5000, 100, 400, 300))),
            Some(1)
        );
        // Degenerate input never panics.
        assert_eq!(choose_monitor_index(&[], &[], Some((0, 0, 10, 10))), None);
        assert_eq!(
            choose_monitor_index(&bounds, &primary, Some((0, 0, 0, 0))),
            Some(1)
        );
    }
}

pub fn encode_png(image: &image::RgbaImage) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgba8(image.clone())
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .map_err(|e| format!("Could not encode the screenshot: {e}"))?;
    Ok(bytes)
}

/// Builds the UI capture (preview, sizes and context) from raw pixels. It runs
/// after the window is back in normal captures, so the pixel grab itself stays
/// short. `active_window` is the window that was in front when the pixels were
/// taken (not the PNG encoding time).
pub fn encode_capture(
    raw: RawCapture,
    active_window: ActiveWindow,
) -> Result<ScreenCapture, String> {
    let full_bytes = encode_png(&raw.image)?;

    let preview_image = if raw.width > 1440 {
        let new_w = 1440u32;
        let new_h = ((raw.height as f64) * (new_w as f64 / raw.width as f64))
            .round()
            .max(1.0) as u32;
        image::imageops::resize(
            &raw.image,
            new_w,
            new_h,
            image::imageops::FilterType::Triangle,
        )
    } else {
        raw.image.clone()
    };
    let preview_bytes = encode_png(&preview_image)?;

    Ok(ScreenCapture {
        preview: format!("data:image/png;base64,{}", STANDARD.encode(&preview_bytes)),
        width: raw.width,
        height: raw.height,
        monitor_name: raw.monitor_name,
        scale_factor: raw.scale_factor,
        active_window,
        monitors: list_monitors(),
        cursor: cursor_position(),
        captured_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        monitor_x: raw.x,
        monitor_y: raw.y,
        full_png_base64: STANDARD.encode(&full_bytes),
    })
}

/// Build a UI-friendly capture. The full-resolution PNG is kept only in the
/// returned struct (and skipped during serialization); the preview is resized.
pub fn capture_screen() -> Result<ScreenCapture, String> {
    let raw = capture_primary_raw()?;
    let active = active_window();
    encode_capture(raw, active)
}

/// Keeps Sollstice's own windows on screen but out of the screenshot while it
/// is held. Windows 10 version 2004 and later support display affinity
/// (`WDA_EXCLUDEFROMCAPTURE`): the windows stay visible to the user and are
/// left out of captures. On older systems no guard can be made and the caller
/// falls back to hiding the window for a moment.
pub struct CaptureExclusion {
    #[cfg(windows)]
    handles: Vec<usize>,
}

impl Drop for CaptureExclusion {
    fn drop(&mut self) {
        #[cfg(windows)]
        for &hwnd in &self.handles {
            win::set_capture_exclusion(hwnd, false);
        }
    }
}

/// Excludes Sollstice's windows from the next screen capture. The first window
/// (the main window) is required: when Windows refuses it, `None` is returned
/// and nothing stays excluded. Further windows (the island) are excluded when
/// possible.
pub fn exclude_from_capture(windows: &[&tauri::WebviewWindow]) -> Option<CaptureExclusion> {
    #[cfg(windows)]
    {
        // Diagnostic override: forces the older hide-and-show fallback, so that
        // path can be exercised on a system that does support display affinity.
        if std::env::var("SOLLSTICE_CAPTURE_HIDE_WINDOW").is_ok_and(|v| v == "1") {
            return None;
        }
        let mut handles: Vec<usize> = Vec::new();
        for (index, window) in windows.iter().enumerate() {
            let hwnd = window.hwnd().map(|h| h.0 as usize).unwrap_or(0);
            let ok = hwnd != 0 && win::set_capture_exclusion(hwnd, true);
            if ok {
                handles.push(hwnd);
            } else if index == 0 {
                for &done in &handles {
                    win::set_capture_exclusion(done, false);
                }
                return None;
            }
        }
        if handles.is_empty() {
            None
        } else {
            Some(CaptureExclusion { handles })
        }
    }
    #[cfg(not(windows))]
    {
        let _ = windows;
        None
    }
}

/// Waits until the desktop compositor has presented a new frame, so a fresh
/// capture exclusion is in effect for the next capture.
pub fn flush_compositor() {
    #[cfg(windows)]
    win::flush_compositor();
}

/// The topmost window that is not Sollstice's own: what the user sees behind
/// Sollstice while Sollstice stays on screen and is left out of the capture.
pub fn window_behind() -> ActiveWindow {
    #[cfg(windows)]
    {
        win::window_behind()
    }
    #[cfg(not(windows))]
    {
        ActiveWindow::default()
    }
}

// ---------------------------------------------------------------------------
// Active window and cursor
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod win {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, POINT, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmFlush, DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        mouse_event, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_HWHEEL,
        MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
        MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, VIRTUAL_KEY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW,
        GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
        IsWindow, IsZoomed, PostMessageW, SetCursorPos, SetForegroundWindow,
        SetWindowDisplayAffinity, SetWindowPos, ShowWindow, GWL_EXSTYLE, SM_CXSCREEN, SM_CYSCREEN,
        SWP_NOACTIVATE, SWP_NOZORDER, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
        WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WM_CLOSE, WS_EX_TOOLWINDOW,
    };

    const VK_SHIFT: u16 = 0x10;
    const VK_CONTROL: u16 = 0x11;
    const VK_MENU: u16 = 0x12;
    const VK_LWIN: u16 = 0x5B;
    const VK_RETURN: u16 = 0x0D;
    const VK_TAB: u16 = 0x09;

    pub fn current_pid() -> u32 {
        // GetCurrentProcessId is cheap and avoids another feature import.
        unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() }
    }

    pub fn process_name(pid: u32) -> String {
        if pid == 0 {
            return String::new();
        }
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return String::new();
            }
            let mut buf = vec![0u16; 1024];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
            CloseHandle(handle);
            if ok == 0 {
                return String::new();
            }
            let full = String::from_utf16_lossy(&buf[..size as usize]);
            Path::new(&full)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or(full)
        }
    }

    pub fn window_title(hwnd: *mut core::ffi::c_void) -> String {
        unsafe {
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; (len as usize) + 1];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            String::from_utf16_lossy(&buf[..n.max(0) as usize])
        }
    }

    pub fn active_window() -> ActiveWindow {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return ActiveWindow::default();
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            ActiveWindow {
                title: window_title(hwnd),
                app: process_name(pid),
                pid,
            }
        }
    }

    /// Sets or clears the display affinity that keeps a window out of screen
    /// captures while it stays visible on the monitor.
    pub fn set_capture_exclusion(hwnd: usize, exclude: bool) -> bool {
        if hwnd == 0 {
            return false;
        }
        let affinity = if exclude {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        unsafe { SetWindowDisplayAffinity(hwnd as *mut core::ffi::c_void, affinity) != 0 }
    }

    pub fn flush_compositor() {
        unsafe {
            let _ = DwmFlush();
        }
    }

    /// Topmost window of another process that is neither minimised, a tool
    /// window (floating palettes, tray flyouts) nor cloaked (suspended UWP
    /// apps): the window behind Sollstice while Sollstice keeps the focus.
    /// `visible_windows` lists the candidates in Z order, top first.
    pub fn window_behind() -> ActiveWindow {
        'next: for entry in visible_windows() {
            let hwnd = entry.hwnd as *mut core::ffi::c_void;
            unsafe {
                if IsIconic(hwnd) != 0 {
                    continue 'next;
                }
                if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & (WS_EX_TOOLWINDOW as isize) != 0 {
                    continue 'next;
                }
                let mut cloaked: u32 = 0;
                let hr = DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_CLOAKED as u32,
                    &mut cloaked as *mut u32 as *mut core::ffi::c_void,
                    std::mem::size_of::<u32>() as u32,
                );
                if hr >= 0 && cloaked != 0 {
                    continue 'next;
                }
                let mut rect = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                if GetWindowRect(hwnd, &mut rect) == 0
                    || rect.right - rect.left < 64
                    || rect.bottom - rect.top < 48
                {
                    continue 'next;
                }
            }
            return ActiveWindow {
                title: entry.title,
                app: entry.app,
                pid: entry.pid,
            };
        }
        ActiveWindow::default()
    }

    pub fn cursor_position() -> CursorPosition {
        unsafe {
            let mut pt = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut pt) == 0 {
                return CursorPosition::default();
            }
            CursorPosition { x: pt.x, y: pt.y }
        }
    }

    pub fn screen_size() -> (i32, i32) {
        unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
    }

    /// HWND of the foreground window, unless Sollstice itself owns it.
    pub fn foreground_target_window() -> usize {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return 0;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == current_pid() {
                0
            } else {
                hwnd as usize
            }
        }
    }

    fn rect_of(hwnd: *mut core::ffi::c_void) -> Option<(i32, i32, i32, i32)> {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        unsafe {
            if GetWindowRect(hwnd, &mut rect) == 0 {
                None
            } else {
                Some((
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                ))
            }
        }
    }

    /// Window rectangle (x, y, width, height in virtual-screen physical pixels)
    /// of the foreground window, unless Sollstice itself has focus.
    pub fn foreground_rect() -> Option<(i32, i32, i32, i32)> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return None;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 || pid == current_pid() {
                return None;
            }
            rect_of(hwnd)
        }
    }

    /// Brings a window to the front even when Windows' foreground lock would
    /// ignore a plain `SetForegroundWindow` from a background process.
    unsafe fn force_foreground(hwnd: *mut core::ffi::c_void) -> bool {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        if GetForegroundWindow() == hwnd {
            return true;
        }
        // A synthetic Alt tap lifts Windows' foreground lock so a background
        // process may bring another window to the front.
        let _ = tap_vk(VK_MENU, false);
        if SetForegroundWindow(hwnd) != 0 && GetForegroundWindow() == hwnd {
            return true;
        }
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        GetForegroundWindow() == hwnd
    }

    pub fn focus_window(handle: usize) -> bool {
        if handle == 0 {
            return false;
        }
        unsafe {
            let hwnd = handle as *mut core::ffi::c_void;
            if IsWindow(hwnd) == 0 {
                return false;
            }
            force_foreground(hwnd)
        }
    }

    pub fn move_mouse(x: i32, y: i32) -> Result<(), String> {
        if !(-100_000..=100_000).contains(&x) || !(-100_000..=100_000).contains(&y) {
            return Err("Those coordinates are outside the valid range.".into());
        }
        unsafe {
            if SetCursorPos(x, y) == 0 {
                return Err(
                    "Windows refused to move the pointer. Check that the desktop is unlocked."
                        .into(),
                );
            }
            // Verify that the pointer really moved there: SetCursorPos clamps to
            // the edge of the desktop and fails silently on a locked desktop.
            let mut pt = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut pt) == 0 || (pt.x - x).abs() > 1 || (pt.y - y).abs() > 1 {
                return Err(format!(
                    "The pointer did not reach ({x}, {y}); it is at ({}, {}). The desktop may be locked or the coordinates are outside every monitor.",
                    pt.x, pt.y
                ));
            }
        }
        Ok(())
    }

    /// Scroll the mouse wheel at (x, y). Positive `amount` scrolls up (or right
    /// when `horizontal` is true); negative scrolls down (or left). One unit is
    /// one wheel notch (120 raw units).
    pub fn scroll(x: i32, y: i32, amount: i32, horizontal: bool) -> Result<(), String> {
        if amount == 0 {
            return Err(
                "Scroll amount must not be zero. Positive scrolls up (or right); negative scrolls down (or left)."
                    .into(),
            );
        }
        if !(-50..=50).contains(&amount) {
            return Err("Scroll amount is too large. Use at most 50 notches per call.".into());
        }
        move_mouse(x, y)?;
        std::thread::sleep(Duration::from_millis(60));
        let flag = if horizontal {
            MOUSEEVENTF_HWHEEL
        } else {
            MOUSEEVENTF_WHEEL
        };
        unsafe {
            mouse_event(flag, 0, 0, amount * 120, 0);
        }
        std::thread::sleep(Duration::from_millis(50));
        Ok(())
    }

    /// Press a mouse button at (x1, y1), move the pointer in small steps to
    /// (x2, y2) and release. The button is always released, even on error.
    pub fn drag(
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        button: &str,
        duration_ms: u64,
    ) -> Result<(), String> {
        let (down, up) = match button.to_lowercase().as_str() {
            "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
            "left" | "" => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            other => {
                return Err(format!(
                    "Unknown mouse button `{other}`. Use left, right or middle."
                ))
            }
        };
        move_mouse(x1, y1)?;
        std::thread::sleep(Duration::from_millis(90));
        send_mouse(down);
        let hold = duration_ms.clamp(120, 4000);
        let steps = ((hold / 16).clamp(8, 80)) as i32;
        std::thread::sleep(Duration::from_millis(60));
        for step in 1..=steps {
            let t = step as f64 / steps as f64;
            let cx = x1 + ((x2 - x1) as f64 * t).round() as i32;
            let cy = y1 + ((y2 - y1) as f64 * t).round() as i32;
            if unsafe { SetCursorPos(cx, cy) } == 0 {
                send_mouse(up);
                return Err(
                    "Windows refused to move the pointer during the drag. Check that the desktop is unlocked."
                        .into(),
                );
            }
            std::thread::sleep(Duration::from_millis((hold / steps as u64).max(8)));
        }
        std::thread::sleep(Duration::from_millis(80));
        send_mouse(up);
        let end = cursor_position();
        if (end.x - x2).abs() > 2 || (end.y - y2).abs() > 2 {
            return Err(format!(
                "The drag ended at ({}, {}) instead of ({x2}, {y2}). The pointer may have reached the edge of the desktop.",
                end.x, end.y
            ));
        }
        Ok(())
    }

    fn send_mouse(flags: u32) {
        unsafe {
            mouse_event(flags, 0, 0, 0, 0);
        }
    }

    pub fn click(x: i32, y: i32, button: &str, double: bool) -> Result<(), String> {
        move_mouse(x, y)?;
        std::thread::sleep(Duration::from_millis(60));
        let (down, up) = match button.to_lowercase().as_str() {
            "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
            "left" | "" => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            other => {
                return Err(format!(
                    "Unknown mouse button `{other}`. Use left, right or middle."
                ))
            }
        };
        send_mouse(down);
        std::thread::sleep(Duration::from_millis(25));
        send_mouse(up);
        if double {
            std::thread::sleep(Duration::from_millis(90));
            send_mouse(down);
            std::thread::sleep(Duration::from_millis(25));
            send_mouse(up);
        }
        Ok(())
    }

    fn key_input(vk: u16, up: bool, extended: bool) -> INPUT {
        let mut flags: KEYBD_EVENT_FLAGS = 0;
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk as VIRTUAL_KEY,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send(inputs: &[INPUT]) -> Result<(), String> {
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            )
        };
        if sent != inputs.len() as u32 {
            return Err(
                "Windows rejected the simulated input. If an elevated window has focus, Windows blocks input from normal apps."
                    .into(),
            );
        }
        Ok(())
    }

    fn tap_vk(vk: u16, extended: bool) -> Result<(), String> {
        send(&[
            key_input(vk, false, extended),
            key_input(vk, true, extended),
        ])
    }

    fn unicode_input(unit: u16, up: bool) -> INPUT {
        let mut flags: KEYBD_EVENT_FLAGS = KEYEVENTF_UNICODE;
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: unit,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    pub fn type_text(text: &str) -> Result<(), String> {
        if text.is_empty() {
            return Err("No text was provided.".into());
        }
        if text.chars().count() > 20_000 {
            return Err(
                "That is too much text to type in one step (limit 20,000 characters).".into(),
            );
        }
        let mut typed = 0usize;
        for ch in text.chars() {
            match ch {
                '\n' => {
                    tap_vk(VK_RETURN, false)?;
                }
                '\r' => {}
                '\t' => {
                    tap_vk(VK_TAB, false)?;
                }
                other => {
                    let mut units = [0u16; 2];
                    for unit in other.encode_utf16(&mut units).iter() {
                        send(&[unicode_input(*unit, false), unicode_input(*unit, true)])?;
                    }
                }
            }
            typed += 1;
            // A short pause lets the focused control process each key before
            // the next one arrives. Without it, fast Unicode bursts (for
            // example in Windows 11 Notepad) could drop or repeat characters.
            if typed % 2 == 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        Ok(())
    }

    fn map_key(token: &str) -> Option<(u16, bool)> {
        let t = token.trim().to_lowercase();
        let simple = match t.as_str() {
            "enter" | "return" => Some((0x0D, false)),
            "tab" => Some((0x09, false)),
            "escape" | "esc" => Some((0x1B, false)),
            "space" => Some((0x20, false)),
            "backspace" | "back" => Some((0x08, false)),
            "delete" | "del" => Some((0x2E, true)),
            "insert" | "ins" => Some((0x2D, true)),
            "home" => Some((0x24, true)),
            "end" => Some((0x23, true)),
            "pageup" | "pgup" => Some((0x21, true)),
            "pagedown" | "pgdn" => Some((0x22, true)),
            "up" | "arrowup" => Some((0x26, true)),
            "down" | "arrowdown" => Some((0x28, true)),
            "left" | "arrowleft" => Some((0x25, true)),
            "right" | "arrowright" => Some((0x27, true)),
            "plus" => Some((0xBB, false)),
            "minus" => Some((0xBD, false)),
            "comma" => Some((0xBC, false)),
            "period" => Some((0xBE, false)),
            "slash" => Some((0xBF, false)),
            _ => None,
        };
        if simple.is_some() {
            return simple;
        }
        if let Some(rest) = t.strip_prefix('f') {
            if let Ok(n) = rest.parse::<u16>() {
                if (1..=12).contains(&n) {
                    return Some((0x70 + n - 1, false));
                }
            }
        }
        let chars: Vec<char> = token.trim().chars().collect();
        if chars.len() == 1 {
            let c = chars[0].to_ascii_uppercase();
            if c.is_ascii_uppercase() || c.is_ascii_digit() {
                return Some((c as u16, false));
            }
        }
        None
    }

    fn modifier_vk(token: &str) -> Option<u16> {
        match token.trim().to_lowercase().as_str() {
            "ctrl" | "control" => Some(VK_CONTROL),
            "alt" => Some(VK_MENU),
            "shift" => Some(VK_SHIFT),
            "win" | "meta" | "cmd" | "super" => Some(VK_LWIN),
            _ => None,
        }
    }

    pub fn press_key(combo: &str) -> Result<(), String> {
        let combo = combo.trim();
        if combo.is_empty() {
            return Err(
                "No key was provided. Use a name like ENTER, TAB, CTRL+L or ALT+F4.".into(),
            );
        }
        let parts: Vec<&str> = combo
            .split('+')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        if parts.is_empty() {
            return Err("No key was provided.".into());
        }
        let (key_token, modifier_tokens) = parts.split_last().unwrap();
        let mut modifiers: Vec<u16> = Vec::new();
        for m in modifier_tokens {
            match modifier_vk(m) {
                Some(vk) => modifiers.push(vk),
                None => {
                    return Err(format!(
                        "Unknown modifier `{m}`. Use Ctrl, Alt, Shift or Win."
                    ))
                }
            }
        }
        let (vk, extended) = map_key(key_token).ok_or_else(|| {
            format!(
                "Sollstice does not recognise the key `{key_token}`. Use letters, digits, F1–F12, ENTER, TAB, ESC, SPACE, BACKSPACE, DELETE, arrows, HOME, END, PAGEUP, PAGEDOWN, INSERT, or a combo like CTRL+L."
            )
        })?;
        let mut down: Vec<INPUT> = modifiers
            .iter()
            .map(|m| key_input(*m, false, false))
            .collect();
        down.push(key_input(vk, false, extended));
        send(&down)?;
        std::thread::sleep(Duration::from_millis(20));
        let mut up: Vec<INPUT> = vec![key_input(vk, true, extended)];
        up.extend(modifiers.iter().rev().map(|m| key_input(*m, true, false)));
        send(&up)?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // Open windows, clipboard and window management
    // ------------------------------------------------------------------

    #[derive(Clone)]
    struct WindowEntry {
        hwnd: usize,
        title: String,
        app: String,
        pid: u32,
    }

    /// Visible, unowned top-level windows of other processes that have a title.
    fn visible_windows() -> Vec<WindowEntry> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetWindow, IsWindowVisible, GW_OWNER,
        };
        unsafe extern "system" fn collect(hwnd: *mut core::ffi::c_void, lparam: isize) -> i32 {
            let out = &mut *(lparam as *mut Vec<WindowEntry>);
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            if !GetWindow(hwnd, GW_OWNER).is_null() {
                return 1;
            }
            let title = window_title(hwnd);
            let title = title.trim();
            if title.is_empty() {
                return 1;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 || pid == current_pid() {
                return 1;
            }
            let app = process_name(pid);
            if app.is_empty() {
                return 1;
            }
            out.push(WindowEntry {
                hwnd: hwnd as usize,
                title: title.chars().take(300).collect(),
                app,
                pid,
            });
            1
        }
        let mut out: Vec<WindowEntry> = Vec::new();
        unsafe {
            EnumWindows(Some(collect), &mut out as *mut _ as isize);
        }
        out
    }

    pub fn list_open_windows() -> Vec<OpenWindow> {
        let mut seen = std::collections::HashSet::new();
        let mut windows: Vec<WindowEntry> = visible_windows()
            .into_iter()
            .filter(|w| seen.insert((w.app.to_lowercase(), w.title.to_lowercase())))
            .collect();
        windows.sort_by(|a, b| {
            a.app
                .to_lowercase()
                .cmp(&b.app.to_lowercase())
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        windows
            .into_iter()
            .take(30)
            .map(|w| OpenWindow {
                title: w.title,
                app: w.app,
                pid: w.pid,
            })
            .collect()
    }

    pub fn clipboard_read() -> Result<String, String> {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, OpenClipboard,
        };
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        const CF_UNICODETEXT: u32 = 13;
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err(
                    "Windows refused to open the clipboard. Click once on the desktop and try again."
                        .into(),
                );
            }
            let handle = GetClipboardData(CF_UNICODETEXT);
            if handle.is_null() {
                CloseClipboard();
                return Ok(String::new());
            }
            let ptr = GlobalLock(handle) as *const u16;
            let text = if ptr.is_null() {
                String::new()
            } else {
                let mut len = 0usize;
                while len < 200_000 && *ptr.add(len) != 0 {
                    len += 1;
                }
                String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
            };
            if !ptr.is_null() {
                GlobalUnlock(handle);
            }
            CloseClipboard();
            Ok(text)
        }
    }

    pub fn clipboard_write(text: &str) -> Result<(), String> {
        use windows_sys::Win32::Foundation::GlobalFree;
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock};
        const CF_UNICODETEXT: u32 = 13;
        const GMEM_MOVEABLE: u32 = 0x0002;
        if text.len() > 200_000 {
            return Err("Clipboard text is too large (200 KB limit).".into());
        }
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let hmem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
            if hmem.is_null() {
                return Err("Windows could not allocate clipboard memory.".into());
            }
            let dst = GlobalLock(hmem) as *mut u16;
            if dst.is_null() {
                let _ = GlobalFree(hmem);
                return Err("Windows could not lock clipboard memory.".into());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
            GlobalUnlock(hmem);
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                let _ = GlobalFree(hmem);
                return Err(
                    "Windows refused to open the clipboard. Click once on the desktop and try again."
                        .into(),
                );
            }
            EmptyClipboard();
            let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
            CloseClipboard();
            if ok {
                Ok(())
            } else {
                let _ = GlobalFree(hmem);
                Err("Windows refused to store text on the clipboard.".into())
            }
        }
    }

    /// How well one window matches a query. An executable/app name match wins
    /// over a title word, so `notepad` finds Notepad instead of a document that
    /// only mentions the word.
    fn window_match_score(w: &WindowEntry, needle: &str, needle_noexe: &str) -> Option<i32> {
        let app = w.app.to_lowercase();
        let app_stem = app.trim_end_matches(".exe");
        let title = w.title.to_lowercase();
        if app == needle || (!needle_noexe.is_empty() && app_stem == needle_noexe) {
            return Some(100);
        }
        if title == needle {
            return Some(90);
        }
        if !needle_noexe.is_empty() && app_stem.starts_with(needle_noexe) {
            return Some(80);
        }
        if needle_noexe.len() >= 3 && app_stem.ends_with(needle_noexe) {
            return Some(75);
        }
        if title.starts_with(needle) {
            return Some(70);
        }
        if title.contains(needle) {
            return Some(60);
        }
        None
    }

    /// Pick the closest visible window for `query`. Several matching windows
    /// are normal (for example two Notepad windows): the best app match wins,
    /// then the foreground window, then Windows' top-to-bottom order. The user
    /// is never asked to choose a window.
    fn pick_window_match(windows: Vec<WindowEntry>, query: &str) -> Result<WindowEntry, String> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Err(
                "Say which window to change: part of its title or app name, for example `notepad`."
                    .into(),
            );
        }
        let needle_noexe = needle.trim_end_matches(".exe");
        let foreground = unsafe { GetForegroundWindow() } as usize;
        let mut ranked: Vec<(i32, bool, usize, WindowEntry)> = windows
            .into_iter()
            .enumerate()
            .filter_map(|(index, w)| {
                window_match_score(&w, &needle, needle_noexe)
                    .map(|score| (score, w.hwnd == foreground, index, w))
            })
            .collect();
        if ranked.is_empty() {
            return Err(format!(
                "No open window matches `{query}`. Use list_open_apps to see which windows are open."
            ));
        }
        ranked.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        Ok(ranked.remove(0).3)
    }

    /// Find the closest visible window whose title or app name matches `query`.
    fn resolve_window(query: &str) -> Result<WindowEntry, String> {
        pick_window_match(visible_windows(), query)
    }

    /// Window actions with verification. `focus`, `minimize`, `restore`,
    /// `maximize` and `close` need no geometry; `move` needs x and y; `resize`
    /// needs width and height. Every action checks the result before it reports
    /// success, so a refused action is reported as an error.
    pub fn manage_window_geometry(
        action: &str,
        query: &str,
        x: Option<i32>,
        y: Option<i32>,
        width: Option<i32>,
        height: Option<i32>,
    ) -> Result<String, String> {
        let act = match action.trim().to_lowercase().as_str() {
            "focus" | "activate" | "switch" | "open" => "focus",
            "minimize" | "minimise" => "minimize",
            "restore" | "unminimize" | "unminimise" => "restore",
            "maximize" | "maximise" => "maximize",
            "close" | "quit" => "close",
            "move" => "move",
            "resize" => "resize",
            other => {
                return Err(format!(
                    "Unknown window action `{other}`. Use focus, minimize, restore, maximize, close, move or resize."
                ))
            }
        };
        let target = resolve_window(query)?;
        let hwnd = target.hwnd as *mut core::ffi::c_void;
        unsafe {
            match act {
                "focus" => {
                    if force_foreground(hwnd) {
                        return Ok(format!(
                            "Focused window “{}” ({})",
                            target.title, target.app
                        ));
                    }
                    for _ in 0..10 {
                        std::thread::sleep(Duration::from_millis(50));
                        if GetForegroundWindow() == hwnd {
                            return Ok(format!(
                                "Focused window “{}” ({})",
                                target.title, target.app
                            ));
                        }
                    }
                    return Err(format!(
                        "Windows did not let Sollstice bring “{}” ({}) to the front. Click the window once, then try again.",
                        target.title, target.app
                    ));
                }
                "minimize" => {
                    ShowWindow(hwnd, SW_MINIMIZE);
                    std::thread::sleep(Duration::from_millis(180));
                    if IsIconic(hwnd) == 0 {
                        return Err(format!(
                            "Windows did not minimise “{}” ({}).",
                            target.title, target.app
                        ));
                    }
                    return Ok(format!(
                        "Minimised window “{}” ({})",
                        target.title, target.app
                    ));
                }
                "restore" => {
                    ShowWindow(hwnd, SW_RESTORE);
                    std::thread::sleep(Duration::from_millis(180));
                    if IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 {
                        return Err(format!(
                            "Windows did not restore “{}” ({}) to its normal size.",
                            target.title, target.app
                        ));
                    }
                    return Ok(format!(
                        "Restored window “{}” ({})",
                        target.title, target.app
                    ));
                }
                "maximize" => {
                    ShowWindow(hwnd, SW_MAXIMIZE);
                    std::thread::sleep(Duration::from_millis(180));
                    if IsZoomed(hwnd) == 0 {
                        return Err(format!(
                            "Windows did not maximise “{}” ({}).",
                            target.title, target.app
                        ));
                    }
                    return Ok(format!(
                        "Maximised window “{}” ({})",
                        target.title, target.app
                    ));
                }
                "close" => {
                    // The normal close request: the app can still ask to save
                    // changes, which is exactly what should happen.
                    if PostMessageW(hwnd, WM_CLOSE, 0, 0) == 0 {
                        return Err(format!(
                            "Windows refused the close request for “{}” ({}).",
                            target.title, target.app
                        ));
                    }
                    let started = std::time::Instant::now();
                    while started.elapsed() < Duration::from_millis(2200) {
                        std::thread::sleep(Duration::from_millis(60));
                        if IsWindow(hwnd) == 0 {
                            return Ok(format!(
                                "Closed window “{}” ({})",
                                target.title, target.app
                            ));
                        }
                    }
                    return Err(format!(
                        "“{}” ({}) is still open after the close request. The app may be asking to save changes or waiting for an answer. Take a screenshot to see its prompt.",
                        target.title, target.app
                    ));
                }
                "move" | "resize" => {
                    let Some(current) = rect_of(hwnd) else {
                        return Err(format!(
                            "Could not read the position of “{}” ({}).",
                            target.title, target.app
                        ));
                    };
                    let (nx, ny, nw, nh) = if act == "move" {
                        let (Some(nx), Some(ny)) = (x, y) else {
                            return Err("Moving a window needs both x and y integers.".into());
                        };
                        (nx, ny, current.2.max(120), current.3.max(60))
                    } else {
                        let (Some(nw), Some(nh)) = (width, height) else {
                            return Err(
                                "Resizing a window needs both width and height integers.".into()
                            );
                        };
                        if !(160..=16_000).contains(&nw) || !(90..=16_000).contains(&nh) {
                            return Err(
                                "Window size must be between 160×90 and 16000×16000 pixels.".into(),
                            );
                        }
                        (current.0, current.1, nw, nh)
                    };
                    if IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 {
                        ShowWindow(hwnd, SW_RESTORE);
                        std::thread::sleep(Duration::from_millis(120));
                    }
                    if SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        nx,
                        ny,
                        nw,
                        nh,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    ) == 0
                    {
                        return Err(format!(
                            "Windows refused to {act} “{}” ({}).",
                            target.title, target.app
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(140));
                    let after = rect_of(hwnd).unwrap_or((0, 0, 0, 0));
                    if (after.0 - nx).abs() > 2
                        || (after.1 - ny).abs() > 2
                        || (after.2 - nw).abs() > 2
                        || (after.3 - nh).abs() > 2
                    {
                        return Err(format!(
                            "Windows placed “{}” ({}) at ({}, {}) size {}×{} instead of the requested ({}, {}) size {}×{}. The window may have a minimum size or be managed by its app.",
                            target.title, target.app, after.0, after.1, after.2, after.3, nx, ny, nw, nh
                        ));
                    }
                    if act == "move" {
                        return Ok(format!(
                            "Moved window “{}” ({}) to ({}, {})",
                            target.title, target.app, after.0, after.1
                        ));
                    }
                    return Ok(format!(
                        "Resized window “{}” ({}) to {}×{}",
                        target.title, target.app, after.2, after.3
                    ));
                }
                _ => {}
            }
        }
        Err(format!(
            "The window action `{act}` could not be completed for “{}” ({}).",
            target.title, target.app
        ))
    }

    /// Kept for callers that only focus, minimise, restore or maximise.
    pub fn manage_window(action: &str, query: &str) -> Result<String, String> {
        manage_window_geometry(action, query, None, None, None, None)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn entry(hwnd: usize, title: &str, app: &str) -> WindowEntry {
            WindowEntry {
                hwnd,
                title: title.into(),
                app: app.into(),
                pid: 1,
            }
        }

        #[test]
        fn window_matching_prefers_the_app_and_picks_the_best_match() {
            let windows = vec![
                entry(1, "notes.txt - Notepad", "notepad.exe"),
                entry(2, "Untitled - Notepad", "notepad.exe"),
                entry(3, "Chrome - Settings", "chrome.exe"),
                entry(4, "Project notes - Visual Studio Code", "Code.exe"),
            ];
            // App name matches win over title words; the first matching window
            // in top-to-bottom order is the tie-break when none is foreground.
            let picked = pick_window_match(windows.clone(), "notepad").unwrap();
            assert_eq!(picked.app, "notepad.exe");
            assert_eq!(picked.hwnd, 1);
            let picked = pick_window_match(windows.clone(), "chrome.exe").unwrap();
            assert_eq!(picked.hwnd, 3);
            let picked = pick_window_match(windows.clone(), "code").unwrap();
            assert_eq!(picked.hwnd, 4);
            let picked = pick_window_match(windows.clone(), "Settings").unwrap();
            assert_eq!(picked.hwnd, 3);
            // Executable suffixes and prefix forms resolve to the same app.
            let picked = pick_window_match(windows.clone(), "notepad.exe").unwrap();
            assert_eq!(picked.hwnd, 1);
            assert!(pick_window_match(windows, "zzqq no such window").is_err());
            assert!(pick_window_match(Vec::new(), "notepad").is_err());
        }
    }
}

#[cfg(not(windows))]
mod win {
    use super::*;

    pub fn current_pid() -> u32 {
        std::process::id()
    }
    pub fn active_window() -> ActiveWindow {
        ActiveWindow::default()
    }
    pub fn cursor_position() -> CursorPosition {
        CursorPosition::default()
    }
    pub fn screen_size() -> (i32, i32) {
        (0, 0)
    }
    pub fn foreground_target_window() -> usize {
        0
    }
    pub fn focus_window(_handle: usize) -> bool {
        false
    }
    pub fn move_mouse(_x: i32, _y: i32) -> Result<(), String> {
        Err("Mouse control is available on Windows in this release.".into())
    }
    pub fn click(_x: i32, _y: i32, _button: &str, _double: bool) -> Result<(), String> {
        Err("Mouse control is available on Windows in this release.".into())
    }
    pub fn type_text(_text: &str) -> Result<(), String> {
        Err("Keyboard control is available on Windows in this release.".into())
    }
    pub fn press_key(_combo: &str) -> Result<(), String> {
        Err("Keyboard control is available on Windows in this release.".into())
    }
    pub fn list_open_windows() -> Vec<OpenWindow> {
        Vec::new()
    }
    pub fn clipboard_read() -> Result<String, String> {
        Err("Clipboard access is available on Windows in this release.".into())
    }
    pub fn clipboard_write(_text: &str) -> Result<(), String> {
        Err("Clipboard access is available on Windows in this release.".into())
    }
    pub fn manage_window(_action: &str, _query: &str) -> Result<String, String> {
        Err("Window management is available on Windows in this release.".into())
    }
    pub fn manage_window_geometry(
        _action: &str,
        _query: &str,
        _x: Option<i32>,
        _y: Option<i32>,
        _width: Option<i32>,
        _height: Option<i32>,
    ) -> Result<String, String> {
        Err("Window management is available on Windows in this release.".into())
    }
    pub fn foreground_rect() -> Option<(i32, i32, i32, i32)> {
        None
    }
    pub fn scroll(_x: i32, _y: i32, _amount: i32, _horizontal: bool) -> Result<(), String> {
        Err("Mouse control is available on Windows in this release.".into())
    }
    pub fn drag(
        _x1: i32,
        _y1: i32,
        _x2: i32,
        _y2: i32,
        _button: &str,
        _duration_ms: u64,
    ) -> Result<(), String> {
        Err("Mouse control is available on Windows in this release.".into())
    }
}

pub fn current_pid() -> u32 {
    win::current_pid()
}

pub fn active_window() -> ActiveWindow {
    win::active_window()
}

pub fn cursor_position() -> CursorPosition {
    win::cursor_position()
}

pub fn screen_size() -> (i32, i32) {
    win::screen_size()
}

pub fn foreground_target_window() -> usize {
    win::foreground_target_window()
}

pub fn focus_window(handle: usize) -> bool {
    win::focus_window(handle)
}

pub fn move_mouse(x: i32, y: i32) -> Result<(), String> {
    win::move_mouse(x, y)
}

pub fn click(x: i32, y: i32, button: &str, double: bool) -> Result<(), String> {
    win::click(x, y, button, double)
}

pub fn type_text(text: &str) -> Result<(), String> {
    win::type_text(text)
}

pub fn press_key(combo: &str) -> Result<(), String> {
    win::press_key(combo)
}

pub fn list_open_windows() -> Vec<OpenWindow> {
    win::list_open_windows()
}

pub fn clipboard_read() -> Result<String, String> {
    win::clipboard_read()
}

pub fn clipboard_write(text: &str) -> Result<(), String> {
    win::clipboard_write(text)
}

pub fn manage_window(action: &str, query: &str) -> Result<String, String> {
    win::manage_window(action, query)
}

#[allow(clippy::too_many_arguments)]
pub fn manage_window_geometry(
    action: &str,
    query: &str,
    x: Option<i32>,
    y: Option<i32>,
    width: Option<i32>,
    height: Option<i32>,
) -> Result<String, String> {
    win::manage_window_geometry(action, query, x, y, width, height)
}

pub fn scroll(x: i32, y: i32, amount: i32, horizontal: bool) -> Result<(), String> {
    win::scroll(x, y, amount, horizontal)
}

pub fn drag(
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    button: &str,
    duration_ms: u64,
) -> Result<(), String> {
    win::drag(x1, y1, x2, y2, button, duration_ms)
}

// ---------------------------------------------------------------------------
// Safe file helpers
// ---------------------------------------------------------------------------

/// Name of the app data folder used by earlier builds before the rebrand.
pub const LEGACY_DATA_DIR: &str = "dev.sitem.app";
/// Name of the database file used by earlier builds before the rebrand.
pub const LEGACY_DB_FILE: &str = "sitem.db";
/// Name of the app data folder used by Sollstice.
pub const DATA_DIR_NAME: &str = "dev.sollstice.app";
/// Name of the local database file.
pub const DB_FILE: &str = "sollstice.db";

/// Sollstice's own per-user data folder (settings, database, logs, models).
pub fn sollstice_data_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(home_dir)
        .join(DATA_DIR_NAME)
}

fn copy_dir_all(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn dir_is_empty(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|mut it| it.next().is_none())
        .unwrap_or(false)
}

/// Notes and warnings from the one-time data-folder migration.
#[derive(Debug, Default)]
pub struct MigrationReport {
    /// Human-readable description of what was moved or renamed.
    pub note: Option<String>,
    /// Problems the user should know about; the affected files were left in place.
    pub warnings: Vec<String>,
}

/// Move a file, falling back to copy-then-delete when a rename is not possible
/// (for example across volumes). The copy goes to a temporary name first, so a
/// failed copy never leaves a partial file under the final name. When the
/// source cannot be deleted after a successful copy it is left in place.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let name = to
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let tmp = to.with_file_name(format!("{name}.migrating"));
    let _ = std::fs::remove_file(&tmp);
    if let Err(e) = std::fs::copy(from, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, to) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let _ = std::fs::remove_file(from);
    Ok(())
}

/// Rename the legacy database file and its SQLite sidecars (`-wal`, `-shm`)
/// inside `dir`. Nothing is overwritten, and a file that cannot be renamed is
/// left where it is; each failure is reported in `warnings`.
fn rename_legacy_db(dir: &Path, notes: &mut Vec<String>, warnings: &mut Vec<String>) {
    let old_db = dir.join(LEGACY_DB_FILE);
    let new_db = dir.join(DB_FILE);
    if !old_db.is_file() {
        return;
    }
    if new_db.exists() {
        warnings.push(format!(
            "Left the older database {} in place because {} already exists.",
            old_db.display(),
            new_db.display()
        ));
        return;
    }
    if let Err(e) = move_file(&old_db, &new_db) {
        warnings.push(format!(
            "Could not rename the local database {} to {}: {e}. The file was left unchanged and Sollstice will try again on the next start.",
            old_db.display(),
            new_db.display()
        ));
        return;
    }
    let mut sidecars_ok = true;
    for suffix in ["-wal", "-shm"] {
        let from = dir.join(format!("{LEGACY_DB_FILE}{suffix}"));
        let to = dir.join(format!("{DB_FILE}{suffix}"));
        if from.is_file() && !to.exists() {
            if let Err(e) = move_file(&from, &to) {
                sidecars_ok = false;
                warnings.push(format!(
                    "Could not rename {} to {}: {e}. The older file was kept; rename it by hand if recent database changes are missing.",
                    from.display(),
                    to.display()
                ));
            }
        }
    }
    if sidecars_ok {
        notes.push("Renamed the local database file with the new name.".into());
    }
}

/// Upgrade the data folder from an earlier brand.
///
/// * When the new folder is missing or empty, the old folder is moved into
///   place. If a direct rename is not possible (for example across drives) the
///   folder is copied into a temporary sibling and renamed into place, so a
///   failed copy never leaves a partial new folder; the old folder is then
///   removed, or left in place when it cannot be removed.
/// * When the new folder already holds files, both folders are left untouched
///   (nothing is merged or overwritten). The one exception is a recovery: if
///   the new folder has no database while the old folder still has `sitem.db`,
///   the database files and `settings.json` are copied in without overwriting.
/// * Inside the new folder `sitem.db` and its `-wal`/`-shm` files are renamed to
///   `sollstice.db*`. Every failure is reported in `warnings`, and nothing is
///   deleted unless its replacement is safely in place.
pub fn migrate_data_dir(legacy: &Path, new_dir: &Path) -> MigrationReport {
    let mut notes: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    if legacy.is_dir() && legacy != new_dir {
        let new_has_data = new_dir.exists() && !dir_is_empty(new_dir);
        if !new_has_data {
            if new_dir.exists() {
                let _ = std::fs::remove_dir(new_dir);
            }
            match std::fs::rename(legacy, new_dir) {
                Ok(()) => notes.push(format!(
                    "Moved data from the older folder {} to {}.",
                    legacy.display(),
                    new_dir.display()
                )),
                Err(rename_err) => {
                    // A rename can fail across volumes. Stage the copy in a
                    // temporary folder and rename it into place only when it
                    // is complete, so a failed copy cannot hide the old data.
                    let tmp = new_dir.with_file_name(format!("{DATA_DIR_NAME}.migrating"));
                    let _ = std::fs::remove_dir_all(&tmp);
                    let staged = copy_dir_all(legacy, &tmp)
                        .map_err(|e| (e, "copy"))
                        .and_then(|_| {
                            let _ = std::fs::remove_dir(new_dir);
                            std::fs::rename(&tmp, new_dir).map_err(|e| (e, "rename"))
                        });
                    match staged {
                        Ok(()) => {
                            let removed = std::fs::remove_dir_all(legacy).is_ok();
                            notes.push(if removed {
                                format!(
                                    "Copied data from the older folder {} to {} because it could not be moved directly ({rename_err}).",
                                    legacy.display(),
                                    new_dir.display()
                                )
                            } else {
                                format!(
                                    "Copied data from the older folder {} to {} because it could not be moved directly ({rename_err}); the old folder was left in place.",
                                    legacy.display(),
                                    new_dir.display()
                                )
                            });
                        }
                        Err((e, step)) => {
                            let _ = std::fs::remove_dir_all(&tmp);
                            warnings.push(format!(
                                "Could not migrate the older data folder {} to {} ({step} failed: {e}). The old folder was left untouched and Sollstice will try again on the next start.",
                                legacy.display(),
                                new_dir.display()
                            ));
                        }
                    }
                }
            }
        } else if legacy.join(LEGACY_DB_FILE).is_file()
            && !new_dir.join(DB_FILE).exists()
            && !new_dir.join(LEGACY_DB_FILE).exists()
        {
            // Recovery: the new folder has files but no database, while the old
            // folder still holds one (for example after an interrupted upgrade).
            let old_db = legacy.join(LEGACY_DB_FILE);
            let new_db = new_dir.join(DB_FILE);
            match std::fs::copy(&old_db, &new_db) {
                Ok(_) => {
                    for suffix in ["-wal", "-shm"] {
                        let from = legacy.join(format!("{LEGACY_DB_FILE}{suffix}"));
                        let to = new_dir.join(format!("{DB_FILE}{suffix}"));
                        if from.is_file() && !to.exists() {
                            let _ = std::fs::copy(&from, &to);
                        }
                    }
                    let old_settings = legacy.join("settings.json");
                    let new_settings = new_dir.join("settings.json");
                    if old_settings.is_file() && !new_settings.exists() {
                        let _ = std::fs::copy(&old_settings, &new_settings);
                    }
                    notes.push(format!(
                        "Recovered the database and settings from the older folder {} because the new data folder had no database.",
                        legacy.display()
                    ));
                }
                Err(e) => warnings.push(format!(
                    "Could not recover the database from the older folder {}: {e}. The old folder was left untouched.",
                    legacy.display()
                )),
            }
        }
    }
    // Also rename a legacy database that sits inside the new folder itself
    // (for example after an interrupted earlier start).
    if legacy != new_dir && new_dir.is_dir() {
        rename_legacy_db(new_dir, &mut notes, &mut warnings);
    }
    MigrationReport {
        note: if notes.is_empty() {
            None
        } else {
            Some(notes.join(" "))
        },
        warnings,
    }
}

/// Migrate the real per-user data folder once at startup. `data_dir` is the
/// folder Tauri derives from the app identifier (`%APPDATA%\\dev.sollstice.app`).
pub fn migrate_legacy_data(data_dir: &Path) -> MigrationReport {
    let legacy = data_dir
        .parent()
        .map(|p| p.join(LEGACY_DATA_DIR))
        .unwrap_or_else(sollstice_data_dir);
    if legacy == data_dir {
        return MigrationReport::default();
    }
    migrate_data_dir(&legacy, data_dir)
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn is_sensitive(path: &Path, home: &Path) -> bool {
    let rel = path.strip_prefix(home).unwrap_or(path);
    let parts: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .collect();
    let joined = parts.join("/");
    let blocked_components = [
        ".ssh",
        ".aws",
        ".gnupg",
        ".azure",
        ".kube",
        ".docker",
        ".password-store",
        ".bitwarden",
        "credentials",
        "credential",
        "id_rsa",
        "id_ed25519",
    ];
    if parts
        .iter()
        .any(|p| blocked_components.contains(&p.as_str()))
    {
        return true;
    }
    let blocked_fragments = [
        "appdata/local/google/chrome/user data",
        "appdata/local/microsoft/edge/user data",
        "appdata/roaming/mozilla/firefox/profiles",
        "appdata/roaming/opera software",
        "appdata/roaming/microsoft/credentials",
        "appdata/local/microsoft/credentials",
        "appdata/roaming/code/user/globalstorage",
        "appdata/roaming/keepass",
        "appdata/local/1password",
    ];
    if blocked_fragments.iter().any(|f| joined.contains(f)) {
        return true;
    }
    // Browser secret stores are recognisable by file name.
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    [
        "login data",
        "cookies",
        "web data",
        "local state",
        "key4.db",
        "logins.json",
        "cert9.db",
    ]
    .contains(&name.as_str())
}

/// Resolve a user/model supplied path and restrict it to the home folder.
/// Sollstice's own data folder and common credential stores are always blocked.
pub fn resolve_user_path(input: &str, data_dir: &Path) -> Result<PathBuf, String> {
    let raw = input.trim().trim_matches('"').trim_matches('\'');
    if raw.is_empty() {
        return Err("No path was provided.".into());
    }
    if raw.contains('\0') {
        return Err("That path is not valid.".into());
    }
    let home = home_dir();
    let home_canon = home.canonicalize().unwrap_or_else(|_| home.clone());

    let expanded: PathBuf = if raw == "~" {
        home.clone()
    } else if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        home.join(rest)
    } else {
        let p = PathBuf::from(raw);
        if p.is_absolute() {
            p
        } else {
            home.join(p)
        }
    };

    let resolved = if expanded.exists() {
        expanded
            .canonicalize()
            .map_err(|e| format!("Could not access `{raw}`: {e}"))?
    } else {
        // Resolve the nearest existing ancestor so `..` tricks cannot escape.
        let mut tail: Vec<std::ffi::OsString> = Vec::new();
        let mut cursor = expanded.as_path();
        loop {
            if cursor.exists() {
                break;
            }
            match (cursor.file_name(), cursor.parent()) {
                (Some(name), Some(parent)) => {
                    if name == ".." || name == "." {
                        return Err("That path is not valid.".into());
                    }
                    tail.push(name.to_os_string());
                    cursor = parent;
                }
                _ => break,
            }
        }
        let base = cursor
            .canonicalize()
            .map_err(|e| format!("Could not resolve `{raw}`: {e}"))?;
        let mut full = base;
        for part in tail.iter().rev() {
            full.push(part);
        }
        full
    };

    let home_prefix = home_canon.to_string_lossy().to_lowercase();
    let resolved_lower = resolved.to_string_lossy().to_lowercase();
    if !(resolved_lower == home_prefix
        || resolved_lower.starts_with(&format!("{home_prefix}\\"))
        || resolved_lower.starts_with(&format!("{home_prefix}/")))
    {
        return Err(format!(
            "Sollstice's file tools only work inside your home folder ({}). `{raw}` is outside it.",
            home.display()
        ));
    }
    if is_sensitive(&resolved, &home_canon) {
        return Err(format!(
            "`{raw}` looks like a credentials or browser-profile location. Sollstice blocks these paths to protect your secrets."
        ));
    }
    if let Ok(data_canon) = data_dir.canonicalize() {
        if resolved.starts_with(&data_canon) {
            return Err(
                "Sollstice's own data folder is protected and cannot be read or changed by tools."
                    .into(),
            );
        }
    }
    Ok(resolved)
}

fn strip_verbatim(text: &str) -> String {
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        text.to_string()
    }
}

fn display_path(path: &Path) -> String {
    let raw = strip_verbatim(&path.to_string_lossy());
    let home = strip_verbatim(
        &home_dir()
            .canonicalize()
            .unwrap_or_else(|_| home_dir())
            .to_string_lossy(),
    );
    let lower = raw.to_lowercase();
    let home_lower = home.trim_end_matches('\\').to_lowercase();
    if lower == home_lower {
        return "~".into();
    }
    let prefix = format!("{home_lower}\\");
    if lower.starts_with(&prefix) {
        if let Some(rest) = raw.get(home.trim_end_matches('\\').len() + 1..) {
            return format!("~/{}", rest.replace('\\', "/"));
        }
    }
    raw
}

pub fn list_directory(input: &str, data_dir: &Path) -> Result<(String, String), String> {
    let dir = resolve_user_path(input, data_dir)?;
    if !dir.is_dir() {
        return Err(format!("`{}` is not a folder.", display_path(&dir)));
    }
    let mut entries: Vec<(String, bool, u64)> = Vec::new();
    let rd = std::fs::read_dir(&dir)
        .map_err(|e| format!("Could not read `{}`: {e}", display_path(&dir)))?;
    for entry in rd.flatten().take(500) {
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        if is_sensitive(
            &path,
            &home_dir().canonicalize().unwrap_or_else(|_| home_dir()),
        ) {
            continue;
        }
        let meta = entry.metadata().ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        entries.push((name, is_dir, size));
    }
    entries.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
    });
    let total = entries.len();
    let lines: Vec<String> = entries
        .into_iter()
        .take(150)
        .map(|(name, is_dir, size)| {
            if is_dir {
                format!("{name}/")
            } else {
                format!("{name}  ({size} bytes)")
            }
        })
        .collect();
    let summary = format!(
        "Listed {} in {}",
        if total == 1 {
            "1 item".to_string()
        } else {
            format!("{total} items")
        },
        display_path(&dir)
    );
    let mut output = format!("Folder: {}\n", display_path(&dir));
    if lines.is_empty() {
        output.push_str("(empty)\n");
    } else {
        output.push_str(&lines.join("\n"));
        if total > 150 {
            output.push_str(&format!("\n… and {} more items", total - 150));
        }
    }
    Ok((summary, output))
}

pub fn read_file(input: &str, data_dir: &Path) -> Result<(String, String), String> {
    let path = resolve_user_path(input, data_dir)?;
    if !path.is_file() {
        return Err(format!("`{}` is not a file.", display_path(&path)));
    }
    let meta = std::fs::metadata(&path)
        .map_err(|e| format!("Could not read `{}`: {e}", display_path(&path)))?;
    if meta.len() > 2 * 1024 * 1024 {
        return Err(format!(
            "`{}` is {} MB. Sollstice's read tool is limited to text files under 2 MB.",
            display_path(&path),
            meta.len() / (1024 * 1024)
        ));
    }
    let bytes = std::fs::read(&path)
        .map_err(|e| format!("Could not read `{}`: {e}", display_path(&path)))?;
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return Err(format!(
            "`{}` looks like a binary file. Sollstice can only read text files.",
            display_path(&path)
        ));
    }
    let text = String::from_utf8_lossy(&bytes);
    let max_chars = 12_000usize;
    let truncated = text.chars().count() > max_chars;
    let body: String = text.chars().take(max_chars).collect();
    let summary = format!("Read {} ({} bytes)", display_path(&path), meta.len());
    let mut output = format!("File: {}\n\n{}", display_path(&path), body);
    if truncated {
        output.push_str("\n\n[Truncated: the file is longer than 12,000 characters.]");
    }
    Ok((summary, output))
}

pub fn write_file(
    input: &str,
    content: &str,
    append: bool,
    data_dir: &Path,
) -> Result<(String, String), String> {
    let path = resolve_user_path(input, data_dir)?;
    if path.is_dir() {
        return Err(format!(
            "`{}` is a folder, not a file.",
            display_path(&path)
        ));
    }
    if content.len() > 200_000 {
        return Err("That file is larger than Sollstice's 200 KB write limit.".into());
    }
    let existed = path.exists();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Could not create the folder: {e}"))?;
    }
    let final_content = if append && existed {
        let mut existing = std::fs::read_to_string(&path)
            .map_err(|e| format!("Could not read the existing file: {e}"))?;
        existing.push_str(content);
        existing
    } else {
        content.to_string()
    };
    let tmp = path.with_extension(format!(
        "{}.sollstice-tmp",
        path.extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_default()
    ));
    std::fs::write(&tmp, final_content.as_bytes())
        .map_err(|e| format!("Could not write the file: {e}"))?;
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Could not save the file: {e}"));
    }
    let verb = if existed {
        if append {
            "Appended to"
        } else {
            "Updated"
        }
    } else {
        "Created"
    };
    let summary = format!(
        "{verb} {} ({} bytes)",
        display_path(&path),
        final_content.len()
    );
    Ok((summary.clone(), format!("{summary}.")))
}

// ---------------------------------------------------------------------------
// Applications and URLs
// ---------------------------------------------------------------------------

/// Launch an application by name. Installed apps, Start Menu shortcuts and
/// Windows app registrations are checked first; a filesystem search for an
/// executable runs only when nothing is registered. The top-ranked match is
/// chosen automatically; the user is not asked to pick one. See
/// `finder::launch_application`.
pub fn launch_application(name: &str) -> Result<String, String> {
    crate::finder::launch_application(name)
}

pub fn open_url(url: &str) -> Result<String, String> {
    let parsed =
        reqwest::Url::parse(url.trim()).map_err(|_| "That is not a valid URL.".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Sollstice only opens http:// and https:// links.".into());
    }
    open::that_detached(parsed.as_str()).map_err(|e| format!("Could not open the link: {e}"))?;
    Ok(format!("Opened {} in the default browser.", parsed))
}

// ---------------------------------------------------------------------------
// File search, folders and deletion (home folder only, sensitive paths blocked)
// ---------------------------------------------------------------------------

fn short_preview(text: &str, max: usize) -> String {
    let cleaned = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = cleaned.chars().take(max).collect();
    if cleaned.chars().count() > max {
        out.push('…');
    }
    out
}

/// Find files, folders and applications by name. Delegates to `finder`, which
/// searches installed applications, Start Menu shortcuts and every accessible
/// local drive. `input` limits the search to one folder when given.
pub fn search_files(query: &str, input: &str, data_dir: &Path) -> Result<(String, String), String> {
    let outcome = crate::finder::search(query, input, Default::default(), data_dir)?;
    Ok((outcome.summary, outcome.output))
}

pub fn create_folder(input: &str, data_dir: &Path) -> Result<(String, String), String> {
    let path = resolve_user_path(input, data_dir)?;
    if path.exists() {
        return Err(format!("`{}` already exists.", display_path(&path)));
    }
    std::fs::create_dir_all(&path)
        .map_err(|e| format!("Could not create `{}`: {e}", display_path(&path)))?;
    let summary = format!("Created folder {}", display_path(&path));
    Ok((summary.clone(), format!("{summary}.")))
}

/// Delete one file, or one empty folder. Refuses anything else so a mistake
/// cannot wipe a folder tree.
pub fn delete_path(input: &str, data_dir: &Path) -> Result<(String, String), String> {
    let path = resolve_user_path(input, data_dir)?;
    let home = home_dir().canonicalize().unwrap_or_else(|_| home_dir());
    if path == home {
        return Err("Sollstice will not delete your home folder.".into());
    }
    if !path.exists() {
        return Err(format!("`{}` does not exist.", display_path(&path)));
    }
    let meta = std::fs::symlink_metadata(&path)
        .map_err(|e| format!("Could not inspect `{}`: {e}", display_path(&path)))?;
    let ft = meta.file_type();
    if ft.is_dir() && !ft.is_symlink() {
        let mut rd = std::fs::read_dir(&path)
            .map_err(|e| format!("Could not open `{}`: {e}", display_path(&path)))?;
        if rd.next().is_some() {
            return Err(format!(
                "`{}` is not empty. Sollstice only deletes one file or one empty folder at a time.",
                display_path(&path)
            ));
        }
        std::fs::remove_dir(&path)
            .map_err(|e| format!("Could not delete `{}`: {e}", display_path(&path)))?;
    } else {
        std::fs::remove_file(&path)
            .map_err(|e| format!("Could not delete `{}`: {e}", display_path(&path)))?;
    }
    let kind = if ft.is_dir() { "folder" } else { "file" };
    Ok((
        format!("Deleted {kind} {}", display_path(&path)),
        format!(
            "Permanently deleted {kind} `{}`. This cannot be undone.",
            display_path(&path)
        ),
    ))
}

pub fn system_info() -> (String, String) {
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(0);
    let (w, h) = screen_size();
    let os = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    let summary = format!("{os} · {cpus} logical CPUs · display {w}×{h}");
    let output = format!(
        "Operating system: {os}\nLogical CPUs: {cpus}\nPrimary display: {w}×{h} physical pixels\nHome folder: {}\nLocal time: {}\nSollstice version: {}",
        home_dir().display(),
        chrono::Local::now().format("%A, %d %B %Y, %H:%M"),
        env!("CARGO_PKG_VERSION")
    );
    (summary, output)
}

// ---------------------------------------------------------------------------
// Command and code execution (always behind an approval, off by default)
// ---------------------------------------------------------------------------

fn clamp_output(text: &str, max: usize) -> String {
    let trimmed = text.trim_end();
    let count = trimmed.chars().count();
    if count <= max {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max).collect();
        out.push_str(&format!("\n[Output truncated: {count} characters total.]"));
        out
    }
}

/// Read a child pipe to EOF on a helper thread, keeping at most `cap` bytes.
/// Draining the pipe prevents a chatty command from blocking on a full pipe
/// while the parent waits for the process to exit.
fn drain_pipe<R: std::io::Read + Send + 'static>(
    mut pipe: R,
    cap: usize,
) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match pipe.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let room = cap.saturating_sub(kept.len());
                    if room > 0 {
                        kept.extend_from_slice(&buf[..n.min(room)]);
                    }
                }
            }
        }
        let _ = tx.send(kept);
    });
    rx
}

fn read_drained(rx: Option<std::sync::mpsc::Receiver<Vec<u8>>>) -> String {
    match rx.and_then(|r| r.recv_timeout(Duration::from_millis(600)).ok()) {
        Some(bytes) => String::from_utf8_lossy(&bytes).to_string(),
        None => String::new(),
    }
}

/// Stop the child and any processes it started (for example `ping` started by
/// `cmd.exe /C`), so a timed-out command leaves nothing running.
fn kill_process_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        let pid = child.id().to_string();
        let _ = Command::new("taskkill.exe")
            .args(["/PID", &pid, "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn run_process(
    program: &str,
    args: &[String],
    cwd: &Path,
    timeout: Duration,
) -> Result<(i32, String, String), String> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("`{program}` was not found on this PC. Install it or add it to PATH, then try again.")
        } else {
            format!("Could not start `{program}`: {e}")
        }
    })?;
    let stdout_rx = child.stdout.take().map(|pipe| drain_pipe(pipe, 32_000));
    let stderr_rx = child.stderr.take().map(|pipe| drain_pipe(pipe, 16_000));
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() >= timeout {
                    kill_process_tree(&mut child);
                    return Err(format!(
                        "The program was stopped after {} seconds (time limit).",
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            Err(e) => {
                kill_process_tree(&mut child);
                return Err(format!("Could not wait for `{program}`: {e}"));
            }
        }
    };
    let stdout = read_drained(stdout_rx);
    let stderr = read_drained(stderr_rx);
    Ok((status.code().unwrap_or(-1), stdout, stderr))
}

/// Run an arbitrary shell command in the user's home folder with a 25 s limit.
/// Only called after the user approved the exact command.
pub fn run_command(command: &str) -> Result<(String, String), String> {
    let command = command.trim();
    if command.is_empty() {
        return Err("No command was provided.".into());
    }
    if command.chars().count() > 2000 {
        return Err("That command is too long (2,000 character limit).".into());
    }
    #[cfg(windows)]
    let (program, args) = ("cmd.exe", vec!["/C".to_string(), command.to_string()]);
    #[cfg(not(windows))]
    let (program, args) = ("sh", vec!["-c".to_string(), command.to_string()]);
    let (code, stdout, stderr) = run_process(program, &args, &home_dir(), Duration::from_secs(25))?;
    let mut output = format!("Command: {command}\nExit code: {code}\n");
    if !stdout.trim().is_empty() {
        output.push_str(&format!("stdout:\n{}\n", clamp_output(&stdout, 5000)));
    }
    if !stderr.trim().is_empty() {
        output.push_str(&format!("stderr:\n{}\n", clamp_output(&stderr, 3000)));
    }
    if stdout.trim().is_empty() && stderr.trim().is_empty() {
        output.push_str("(no output)\n");
    }
    let summary = if code == 0 {
        format!("Ran command: {}", short_preview(command, 60))
    } else {
        format!(
            "Command exited with code {code}: {}",
            short_preview(command, 50)
        )
    };
    Ok((summary, output))
}

/// Run a short PowerShell, Python or JavaScript snippet in a temporary file
/// with a 25 s limit. Only called after the user approved the exact snippet.
pub fn run_code(language: &str, code: &str, data_dir: &Path) -> Result<(String, String), String> {
    let lang = language.trim().to_lowercase();
    let (ext, program, base_args): (&str, &str, Vec<&str>) = match lang.as_str() {
        "powershell" | "ps1" | "pwsh" => (
            "ps1",
            "powershell.exe",
            vec![
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ],
        ),
        "python" | "py" | "python3" => ("py", "python", vec!["-X", "utf8"]),
        "javascript" | "js" | "node" => ("mjs", "node", vec![]),
        other => {
            return Err(format!(
                "Unsupported language `{other}`. Use powershell, python or javascript."
            ))
        }
    };
    if code.trim().is_empty() {
        return Err("No code was provided.".into());
    }
    if code.len() > 20_000 {
        return Err("That snippet is larger than Sollstice's 20 KB code limit.".into());
    }
    let dir = data_dir.join("tmp");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Could not prepare the code sandbox folder: {e}"))?;
    let file = dir.join(format!("run-{}.{}", uuid::Uuid::new_v4().simple(), ext));
    std::fs::write(&file, code).map_err(|e| format!("Could not write the snippet: {e}"))?;
    let mut args: Vec<String> = base_args.iter().map(|s| s.to_string()).collect();
    args.push(file.to_string_lossy().to_string());
    let result = run_process(program, &args, &home_dir(), Duration::from_secs(25));
    let _ = std::fs::remove_file(&file);
    let (exit_code, stdout, stderr) = result.map_err(|e| format!("{e} ({lang} snippet)"))?;
    let mut output = format!("Language: {lang}\nExit code: {exit_code}\n");
    if !stdout.trim().is_empty() {
        output.push_str(&format!("stdout:\n{}\n", clamp_output(&stdout, 5000)));
    }
    if !stderr.trim().is_empty() {
        output.push_str(&format!("stderr:\n{}\n", clamp_output(&stderr, 3000)));
    }
    if stdout.trim().is_empty() && stderr.trim().is_empty() {
        output.push_str("(no output)\n");
    }
    let summary = if exit_code == 0 {
        format!("Ran a {lang} snippet (exit code 0)")
    } else {
        format!("{lang} snippet exited with code {exit_code}")
    };
    Ok((summary, output))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_paths_are_allowed_but_traversal_is_not() {
        let home = home_dir();
        let data = home.join("AppData/Local/sollstice-test-data");
        let ok = resolve_user_path("Documents", &data).unwrap();
        assert!(ok.to_string_lossy().to_lowercase().contains("documents"));

        let outside = if cfg!(windows) {
            "C:/Windows/System32/drivers/etc/hosts"
        } else {
            "/etc/hosts"
        };
        assert!(resolve_user_path(outside, &data).is_err());

        let esc = resolve_user_path("../../Windows/System32", &data);
        assert!(esc.is_err());
    }

    #[test]
    fn sensitive_locations_are_blocked() {
        let home = home_dir();
        let data = home.join("AppData/Local/sollstice-test-data");
        let ssh = home.join(".ssh").join("id_ed25519");
        assert!(resolve_user_path(&ssh.to_string_lossy(), &data).is_err());
        let own = data.join("settings.json");
        // The data folder may not exist yet in tests; construct an existing path
        // only when it does, otherwise skip that half of the assertion.
        if data.exists() {
            assert!(resolve_user_path(&own.to_string_lossy(), &data).is_err());
        }
    }

    #[test]
    fn legacy_data_folder_is_migrated_without_losing_settings() {
        let base = std::env::temp_dir().join(format!(
            "sollstice-migrate-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let legacy = base.join("dev.sitem.app");
        let new_dir = base.join("dev.sollstice.app");
        std::fs::create_dir_all(legacy.join("logs")).unwrap();
        std::fs::create_dir_all(legacy.join("stt/models")).unwrap();
        std::fs::write(legacy.join("settings.json"), r#"{"keep":true}"#).unwrap();
        std::fs::write(legacy.join("sitem.db"), b"db-bytes").unwrap();
        std::fs::write(legacy.join("sitem.db-wal"), b"wal-bytes").unwrap();
        std::fs::write(legacy.join("sitem.db-shm"), b"shm-bytes").unwrap();
        std::fs::write(legacy.join("logs/sitem.log"), b"log").unwrap();
        std::fs::write(legacy.join("stt/models/model.bin"), b"model").unwrap();

        // First run: the folder is moved and the database file is renamed.
        let report = migrate_data_dir(&legacy, &new_dir);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        let note = report.note.expect("migration note");
        assert!(note.contains("Moved data"), "{note}");
        assert!(!legacy.exists());
        assert_eq!(
            std::fs::read_to_string(new_dir.join("settings.json")).unwrap(),
            r#"{"keep":true}"#
        );
        assert_eq!(
            std::fs::read(new_dir.join("sollstice.db")).unwrap(),
            b"db-bytes"
        );
        assert_eq!(
            std::fs::read(new_dir.join("sollstice.db-wal")).unwrap(),
            b"wal-bytes"
        );
        assert_eq!(
            std::fs::read(new_dir.join("sollstice.db-shm")).unwrap(),
            b"shm-bytes"
        );
        assert!(!new_dir.join("sitem.db").exists());
        assert!(!new_dir.join("sitem.db-wal").exists());
        assert!(!new_dir.join("sitem.db-shm").exists());
        assert_eq!(
            std::fs::read(new_dir.join("stt/models/model.bin")).unwrap(),
            b"model"
        );
        assert_eq!(
            std::fs::read(new_dir.join("logs/sitem.log")).unwrap(),
            b"log"
        );

        // Second run: nothing to do, nothing changes.
        let report = migrate_data_dir(&legacy, &new_dir);
        assert!(report.note.is_none());
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        assert_eq!(
            std::fs::read(new_dir.join("sollstice.db")).unwrap(),
            b"db-bytes"
        );

        // Existing new data wins over an old folder that reappears: nothing is
        // merged, overwritten or reported.
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("settings.json"), "old").unwrap();
        std::fs::write(new_dir.join("settings.json"), "new").unwrap();
        let report = migrate_data_dir(&legacy, &new_dir);
        assert!(report.note.is_none());
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        assert_eq!(
            std::fs::read_to_string(new_dir.join("settings.json")).unwrap(),
            "new"
        );
        assert_eq!(
            std::fs::read_to_string(legacy.join("settings.json")).unwrap(),
            "old"
        );

        // A folder that was moved earlier but still has the old database name
        // gets its database renamed on the next start.
        std::fs::remove_file(new_dir.join("sollstice.db")).unwrap();
        std::fs::write(new_dir.join("sitem.db"), b"db2").unwrap();
        let report = migrate_data_dir(&legacy, &new_dir);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        let note = report.note.expect("db rename note");
        assert!(note.contains("database"), "{note}");
        assert_eq!(std::fs::read(new_dir.join("sollstice.db")).unwrap(), b"db2");
        assert!(!new_dir.join("sitem.db").exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn interrupted_upgrade_recovers_old_database_without_overwriting() {
        let base = std::env::temp_dir().join(format!(
            "sollstice-recover-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let legacy = base.join("dev.sitem.app");
        let new_dir = base.join("dev.sollstice.app");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::create_dir_all(new_dir.join("logs")).unwrap();
        std::fs::write(legacy.join("sitem.db"), b"old-db").unwrap();
        std::fs::write(legacy.join("sitem.db-wal"), b"old-wal").unwrap();
        std::fs::write(legacy.join("settings.json"), r#"{"a":1}"#).unwrap();
        // The new folder already has a log file but no database yet.
        std::fs::write(new_dir.join("logs/sollstice.log"), b"new-log").unwrap();

        let report = migrate_data_dir(&legacy, &new_dir);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        let note = report.note.expect("recovery note");
        assert!(note.contains("Recovered"), "{note}");
        assert_eq!(
            std::fs::read(new_dir.join("sollstice.db")).unwrap(),
            b"old-db"
        );
        assert_eq!(
            std::fs::read(new_dir.join("sollstice.db-wal")).unwrap(),
            b"old-wal"
        );
        assert_eq!(
            std::fs::read_to_string(new_dir.join("settings.json")).unwrap(),
            r#"{"a":1}"#
        );
        // Existing files in the new folder are kept and the old folder is untouched.
        assert_eq!(
            std::fs::read(new_dir.join("logs/sollstice.log")).unwrap(),
            b"new-log"
        );
        assert_eq!(std::fs::read(legacy.join("sitem.db")).unwrap(), b"old-db");

        // Recovery never replaces a database that the new folder already has.
        std::fs::write(new_dir.join("settings.json"), "new").unwrap();
        std::fs::write(legacy.join("sitem.db"), b"old-db-2").unwrap();
        let report = migrate_data_dir(&legacy, &new_dir);
        assert!(report.note.is_none());
        assert_eq!(
            std::fs::read(new_dir.join("sollstice.db")).unwrap(),
            b"old-db"
        );
        assert_eq!(
            std::fs::read_to_string(new_dir.join("settings.json")).unwrap(),
            "new"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn old_database_is_left_alone_when_the_new_one_already_exists() {
        let base = std::env::temp_dir().join(format!(
            "sollstice-keep-new-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let new_dir = base.join("dev.sollstice.app");
        let missing_legacy = base.join("no-such-old-folder");
        std::fs::create_dir_all(&new_dir).unwrap();
        std::fs::write(new_dir.join("sollstice.db"), b"new-db").unwrap();
        std::fs::write(new_dir.join("sitem.db"), b"old-db").unwrap();

        let report = migrate_data_dir(&missing_legacy, &new_dir);
        assert!(report.note.is_none());
        assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
        assert!(
            report.warnings[0].contains("Left the older database"),
            "{:?}",
            report.warnings
        );
        // Neither file is overwritten or removed.
        assert_eq!(
            std::fs::read(new_dir.join("sollstice.db")).unwrap(),
            b"new-db"
        );
        assert_eq!(std::fs::read(new_dir.join("sitem.db")).unwrap(), b"old-db");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn urls_are_validated() {
        assert!(open_url("file:///C:/Windows/win.ini").is_err());
        assert!(open_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn dangerous_apps_are_rejected() {
        assert!(launch_application("cmd").is_err());
        assert!(launch_application("powershell").is_err());
        assert!(launch_application("script.bat").is_err());
        assert!(launch_application("").is_err());
    }

    #[test]
    #[cfg(windows)]
    fn run_process_drains_large_output_without_deadlock() {
        let dir = std::env::temp_dir();
        let args = vec![
            "/C".to_string(),
            "for /L %i in (1,1,4000) do @echo 0123456789012345678901234567890123456789".to_string(),
        ];
        let (code, stdout, stderr) =
            run_process("cmd.exe", &args, &dir, Duration::from_secs(20)).unwrap();
        assert_eq!(code, 0, "stderr: {stderr}");
        assert!(stdout.starts_with("0123456789"));
        assert!(
            stdout.len() <= 32_000,
            "output is capped while the pipe is drained"
        );
    }
}
