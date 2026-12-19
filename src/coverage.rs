use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Accessibility::*;

thread_local! {static OWNER:Cell<HWND>=const{Cell::new(std::ptr::null_mut())};}

// Coalesce rapid focus changes and let the incoming window settle before measuring it.
pub unsafe fn watch(owner: HWND) -> HWINEVENTHOOK {
    unsafe extern "system" fn focus(
        _: HWINEVENTHOOK,
        _: u32,
        _: HWND,
        _: i32,
        _: i32,
        _: u32,
        _: u32,
    ) {
        let h = OWNER.get();
        if !h.is_null() {
            SetTimer(h, 3, 90, None);
        }
    }
    OWNER.set(owner);
    SetWinEventHook(
        EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_FOREGROUND,
        std::ptr::null_mut(),
        Some(focus),
        0,
        0,
        WINEVENT_OUTOFCONTEXT,
    )
}
pub unsafe fn unwatch(hook: HWINEVENTHOOK) {
    OWNER.set(std::ptr::null_mut());
    if !hook.is_null() {
        UnhookWinEvent(hook);
    }
}

fn fills(r: RECT, target: RECT) -> bool {
    let gap = ((target.bottom - target.top) / 200).clamp(3, 10);
    r.left <= target.left + gap
        && r.right >= target.right - gap
        && r.top <= target.top + gap
        && r.bottom >= target.bottom - gap
}

unsafe fn covers(h: HWND) -> bool {
    if h.is_null() || IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
        return false;
    }
    let mut id = 0;
    GetWindowThreadProcessId(h, &mut id);
    if id == GetCurrentProcessId() {
        return false;
    }
    let mut rect: RECT = zeroed();
    if GetWindowRect(h, &mut rect) == 0 {
        return false;
    }
    let mut info: MONITORINFO = zeroed();
    info.cbSize = size_of::<MONITORINFO>() as _;
    if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONULL), &mut info) == 0 {
        return false;
    }
    let full = |r| fills(r, info.rcMonitor) || fills(r, info.rcWork);
    if !full(rect) {
        return false;
    }
    let mut name = [0; 128];
    let n = GetClassNameW(h, name.as_mut_ptr(), 128);
    if matches!(
        String::from_utf16_lossy(&name[..n as usize]).as_str(),
        "WorkerW" | "Progman" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "#32768"
    ) {
        return false;
    }
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if ex & WS_EX_LAYERED != 0 {
        let (mut key, mut alpha, mut flags) = (0, 0, 0);
        if ex & WS_EX_TRANSPARENT != 0
            || (GetLayeredWindowAttributes(h, &mut key, &mut alpha, &mut flags) != 0
                && flags & LWA_ALPHA != 0
                && alpha == 0)
        {
            return false;
        }
    }
    let mut cloak = 0u32;
    if DwmGetWindowAttribute(h, DWMWA_CLOAKED as _, (&mut cloak as *mut u32).cast(), 4) == 0
        && cloak != 0
    {
        return false;
    }
    // The outer bounds include invisible resize borders. Prefer the visible frame.
    let mut frame: RECT = zeroed();
    DwmGetWindowAttribute(
        h,
        DWMWA_EXTENDED_FRAME_BOUNDS as _,
        (&mut frame as *mut RECT).cast(),
        size_of::<RECT>() as _,
    ) != 0
        || frame.right <= frame.left
        || full(frame)
        || IsZoomed(h) != 0
}

pub unsafe fn covered() -> bool {
    struct Search {
        foreground: HWND,
        shell: HWND,
        found: bool,
    }
    unsafe extern "system" fn visit(h: HWND, data: LPARAM) -> i32 {
        let search = &mut *(data as *mut Search);
        if h == search.shell {
            return 0;
        }
        if h != search.foreground && covers(h) {
            search.found = true;
            return 0;
        }
        1
    }
    let foreground = GetForegroundWindow();
    if covers(foreground) {
        return true;
    }
    let mut search = Search {
        foreground,
        shell: GetShellWindow(),
        found: false,
    };
    EnumWindows(Some(visit), (&mut search as *mut Search) as _);
    search.found
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn borderless_and_partial() {
        let screen = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        assert!(fills(
            RECT {
                top: 3,
                left: -1925,
                ..screen
            },
            screen
        ));
        assert!(!fills(
            RECT {
                right: -960,
                ..screen
            },
            screen
        ));
        assert!(!fills(
            RECT {
                bottom: 980,
                ..screen
            },
            screen
        ));
    }
}
