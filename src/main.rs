#![windows_subsystem = "windows"]
mod cache;
mod coverage;
mod gpu;
mod library;
mod mapped;
mod patch;
mod scene;
mod startup;
mod storage;
mod surface;
mod ui;
use scene::*;
use std::time::{Duration, Instant};
use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    path::PathBuf,
    ptr::{null, null_mut},
};
mod video;
use video::Player;
use windows_sys::{
    w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{
            Com::*, LibraryLoader::*, Power::*, RemoteDesktop::*,
            SystemServices::GUID_CONSOLE_DISPLAY_STATE, Threading::*,
        },
        UI::{Controls::Dialogs::*, HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
};
const TRAY: u32 = WM_APP + 1;
const CMD: u32 = WM_APP + 2;
const CLASS: *const u16 = w!("NrDesk.Control");
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn dir() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned()
}
fn alert(s: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(s).as_ptr(),
            w!("NrDesk"),
            MB_OK | MB_ICONWARNING,
        );
    }
}
enum Content {
    Art(Scene),
    Video(Player),
}
thread_local! {static VIEW:RefCell<Option<Content>>=const{RefCell::new(None)};}
unsafe fn paint(h: HWND) {
    let mut ps = zeroed();
    let dc = BeginPaint(h, &mut ps);
    let mut r = zeroed();
    GetClientRect(h, &mut r);
    VIEW.with_borrow(|v| match v {
        Some(Content::Art(s)) if gpu::paint(h, r, (&s.pixels, W, H)) => {}
        Some(Content::Video(p)) if gpu::paint(h, r, p.pixels()) => {}
        Some(Content::Art(s)) => {
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: W as _,
                biHeight: -(H as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..zeroed()
            };
            StretchDIBits(
                dc,
                0,
                0,
                r.right,
                r.bottom,
                0,
                0,
                W as _,
                H as _,
                s.pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
        Some(Content::Video(p)) => {
            p.draw(dc, r);
        }
        _ => {}
    });
    EndPaint(h, &ps);
}
unsafe extern "system" fn wall(h: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_PAINT => {
            paint(h);
            0
        }
        WM_ERASEBKGND => 1,
        WM_NCHITTEST => HTTRANSPARENT as _,
        _ => DefWindowProcW(h, m, a, b),
    }
}
unsafe extern "system" fn control(h: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        TRAY => {
            match b as u32 {
                WM_LBUTTONUP => {
                    PostMessageW(h, CMD, 110, 0);
                }
                WM_RBUTTONUP => {
                    PostMessageW(h, CMD, 100, 0);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            PostQuitMessage(0);
            0
        }
        WM_WTSSESSION_CHANGE => {
            if a == WTS_SESSION_LOCK as usize || a == WTS_SESSION_UNLOCK as usize {
                PostMessageW(h, CMD, 102, (a == WTS_SESSION_LOCK as usize) as isize);
            }
            0
        }
        WM_POWERBROADCAST if a == PBT_POWERSETTINGCHANGE as usize && b != 0 => {
            // Copy the fixed header safely even when the sender supplies a bad address.
            let mut evt: POWERBROADCAST_SETTING = zeroed();
            let ok = windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory(
                GetCurrentProcess(),
                b as *const _,
                (&mut evt as *mut POWERBROADCAST_SETTING).cast(),
                size_of::<POWERBROADCAST_SETTING>(),
                null_mut(),
            );
            let g = evt.PowerSetting;
            let expected = GUID_CONSOLE_DISPLAY_STATE;
            if ok != 0
                && evt.DataLength == 4
                && (g.data1, g.data2, g.data3, g.data4)
                    == (
                        expected.data1,
                        expected.data2,
                        expected.data3,
                        expected.data4,
                    )
            {
                PostMessageW(h, CMD, 103, (evt.Data[0] == 0) as isize);
            }
            1
        }
        WM_DISPLAYCHANGE => {
            PostMessageW(h, CMD, 101, 0);
            0
        }
        _ => DefWindowProcW(h, m, a, b),
    }
}
// Find the shell surface behind the desktop icon view. Newer Explorer
// versions keep both the wallpaper and icon view under Progman.
unsafe fn desktop() -> Option<(HWND, HWND)> {
    let prog = FindWindowW(w!("Progman"), null());
    if prog.is_null() {
        return None;
    }
    SendMessageTimeoutW(prog, 0x052c, 13, 1, SMTO_ABORTIFHUNG, 1200, null_mut());
    let view = FindWindowExW(prog, null_mut(), w!("SHELLDLL_DefView"), null());
    if !view.is_null() && GetWindowLongW(prog, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP != 0
    {
        return Some((prog, view));
    }
    let mut top = null_mut();
    loop {
        top = FindWindowExW(null_mut(), top, null(), null());
        if top.is_null() {
            break;
        }
        if !FindWindowExW(top, null_mut(), w!("SHELLDLL_DefView"), null()).is_null() {
            let worker = FindWindowExW(null_mut(), top, w!("WorkerW"), null());
            if !worker.is_null() {
                return Some((worker, null_mut()));
            }
            break;
        }
    }
    None
}
unsafe fn place(h: HWND, parent: HWND, after: HWND) {
    let mut pt = POINT {
        x: GetSystemMetrics(SM_XVIRTUALSCREEN),
        y: GetSystemMetrics(SM_YVIRTUALSCREEN),
    };
    ScreenToClient(parent, &mut pt);
    SetWindowPos(
        h,
        after,
        pt.x,
        pt.y,
        GetSystemMetrics(SM_CXVIRTUALSCREEN),
        GetSystemMetrics(SM_CYVIRTUALSCREEN),
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
}
unsafe fn choose(owner: HWND) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let mut f: OPENFILENAMEW = zeroed();
    f.lStructSize = size_of::<OPENFILENAMEW>() as _;
    f.hwndOwner = owner;
    f.lpstrFilter = w!("Video files\0*.mp4;*.wmv;*.mov;*.m4v\0\0");
    f.lpstrFile = buf.as_mut_ptr();
    f.nMaxFile = buf.len() as _;
    f.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT;
    if GetOpenFileNameW(&mut f) == 0 {
        return None;
    }
    use std::os::windows::ffi::OsStringExt;
    Some(std::ffi::OsString::from_wide(&buf[..buf.iter().position(|&x| x == 0)?]).into())
}
struct App {
    owner: HWND,
    h: HWND,
    theme: usize,
    fps: u32,
    manual: bool,
    locked: bool,
    screen_off: bool,
    auto: bool,
    battery: bool,
    startup: bool,
    hardware: bool,
    decode: bool,
    idle: bool,
    until: Option<Instant>,
    active_cache: Option<PathBuf>,
    paused: bool,
    tick: u32,
    deadline: Instant,
    video: Option<PathBuf>,
    job: Option<cache::Job>,
    import: Option<std::thread::JoinHandle<std::io::Result<PathBuf>>>,
    saved: Vec<PathBuf>,
    fit: usize,
}
impl App {
    unsafe fn menu(&self) -> usize {
        let menu = CreatePopupMenu();
        let item = |id: usize, label: &str, on: bool| {
            AppendMenuW(
                menu,
                if on { MF_CHECKED } else { MF_STRING },
                id,
                wide(label).as_ptr(),
            );
        };
        let line = || {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
        };
        AppendMenuW(
            menu,
            MF_DISABLED,
            0,
            if self.paused {
                w!("NrDesk    /    Paused")
            } else {
                w!("NrDesk    /    Playing")
            },
        );
        line();
        item(110, "Open NrDesk", false);
        for (i, name) in NAMES.iter().enumerate() {
            item(i + 1, name, self.video.is_none() && self.theme == i)
        }
        item(4, "Add live wallpaper…", self.video.is_some());
        line();
        {
            for rate in [4, 8, 16, 30] {
                item(rate + 20, &format!("{rate} fps"), self.fps == rate as u32)
            }
            line();
        }
        item(5, if self.manual { "Resume" } else { "Pause" }, false);
        item(6, "Pause when screen is covered", self.auto);
        item(7, "Pause on battery", self.battery);
        item(10, "GPU rendering", self.hardware);
        item(13, "Pause after 5 minutes idle", self.idle);
        item(14, "Pause for 15 minutes", self.until.is_some());
        line();
        item(9, "Exit NrDesk", false);
        let mut pt = zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(self.owner);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            self.owner,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(self.owner, WM_NULL, 0, 0);
        id as _
    }
    unsafe fn load(&mut self, path: Option<PathBuf>) {
        self.job = None;
        self.import = None;
        if let Some(path) = path {
            if path.parent() != Some(library::root().as_path()) || !library::poster(&path).is_file()
            {
                self.import = Some(std::thread::spawn(move || library::import(path)));
                if VIEW.with_borrow(Option::is_none) {
                    VIEW.set(Some(Content::Art(Scene::new(self.theme))));
                }
                self.refresh(true);
                return;
            }

            match cache::prepare(&path, self.fps, self.fit, self.decode) {
                Ok(cache::Source::Ready(file)) => {
                    self.video = Some(path);
                    self.play(file);
                    return;
                }
                Ok(cache::Source::Preparing(job)) => {
                    self.video = Some(path);
                    self.job = Some(job);
                    if VIEW.with_borrow(|v| !matches!(v, Some(Content::Art(_)))) {
                        VIEW.set(Some(Content::Art(Scene::new(self.theme))));
                    }
                }
                Err(e) => {
                    alert(&format!("Could not prepare video. Check tools/ffmpeg.exe and available disk space.\n{e}"));
                    if self.video.is_some() || VIEW.with_borrow(Option::is_none) {
                        self.load(None);
                    }
                    return;
                }
            }
        } else {
            self.active_cache = None;
            self.video = None;
            VIEW.set(Some(Content::Art(Scene::new(self.theme))));
        }
        InvalidateRect(self.h, null(), 0);
        self.refresh(true);
    }
    unsafe fn delete_video(&mut self, index: usize) {
        let Some(path) = self.saved.get(index).cloned() else {
            return;
        };
        let active = self.video.as_ref() == Some(&path);
        let extra = if active {
            "\n\nA built-in scene will replace the active wallpaper."
        } else {
            ""
        };
        let text = format!("Permanently delete “{}” from My Library?\n\nNrDesk will remove its saved copy, preview and playback caches. Files outside the library will stay untouched.{extra}",path.file_name().unwrap().to_string_lossy());
        if MessageBoxW(
            ui::handle(),
            wide(&text).as_ptr(),
            w!("Delete wallpaper"),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        ) != IDYES
        {
            return;
        }
        if active {
            self.load(None);
        }
        if let Err(e) = library::delete(&path) {
            alert(&format!("Could not finish deleting the wallpaper.\n{e}"));
        }
        self.saved = library::list();
    }
    unsafe fn play(&mut self, file: PathBuf) {
        match Player::open(&file) {
            Ok(p) => {
                self.active_cache = Some(file.clone());
                VIEW.set(Some(Content::Video(p)));
                if let Some(path) = &self.video {
                    cache::prune(&file, path);
                }
                self.refresh(true);
                InvalidateRect(self.h, null(), 0);
            }
            Err(e) => {
                self.load(None);
                self.save();
                alert(&format!("Could not decode the prepared wallpaper.\n{e}"))
            }
        }
    }
    unsafe fn check_job(&mut self) {
        if self.import.as_ref().is_some_and(|task| task.is_finished()) {
            let task = self.import.take().unwrap();
            self.saved = library::list();
            match task
                .join()
                .unwrap_or_else(|_| Err(std::io::Error::other("Import interrupted")))
            {
                Ok(p) => {
                    self.load(Some(p));
                    self.save();
                }
                Err(e) => {
                    self.refresh(true);
                    alert(&format!("Could not save this video to the library.\n{e}"));
                }
            }
        }
        if let Some(job) = &mut self.job {
            match job.poll() {
                Ok(false) => {}
                Ok(true) => {
                    let path = job.output.clone();
                    self.job = None;
                    self.play(path);
                }
                Err(e) if e.kind() == std::io::ErrorKind::Unsupported && self.decode => {
                    self.decode = false;
                    self.load(self.video.clone());
                    self.save();
                }
                Err(e) => {
                    self.load(None);
                    self.save();
                    alert(&format!("Could not prepare this wallpaper. Check the video and free disk space.\n{e}"))
                }
            }
        }
    }
    unsafe fn refresh(&mut self, force: bool) {
        let mut power = zeroed();
        let expired = self.until.is_some_and(|end| Instant::now() >= end);
        if expired {
            self.until = None;
        }
        let pause = self.import.is_some()
            || self.until.is_some()
            || (self.idle && inactive())
            || self.job.is_some()
            || self.manual
            || self.locked
            || self.screen_off
            || (self.auto && coverage::covered())
            || (self.battery && GetSystemPowerStatus(&mut power) != 0 && power.ACLineStatus == 0);

        if expired || force || pause != self.paused {
            self.paused = pause;
            KillTimer(self.owner, 2);
            if !pause {
                self.deadline = Instant::now();
                self.schedule();
            }
            ui::sync(self);
        }
    }
    // Correct for the coarse resolution of WM_TIMER without raising system timer frequency.
    unsafe fn schedule(&mut self) {
        let ticks = VIEW.with_borrow_mut(|v| match v {
            Some(Content::Video(p)) => p.hold(),
            _ => 1,
        });
        let interval = Duration::from_secs_f64(ticks as f64 / self.fps as f64);
        self.deadline += interval;
        let now = Instant::now();
        if self.deadline <= now {
            self.deadline = now + interval;
        }
        SetTimer(
            self.owner,
            2,
            (self.deadline - now).as_millis().max(10) as u32,
            None,
        );
    }
    fn save(&self) {
        if self.import.is_some() {
            return;
        }
        let file = self
            .video
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let _ = storage::replace(
            &dir().join("settings.txt"),
            format!(
                "{} {} {} {} {} v2 {} {} {}\n{}",
                self.theme,
                self.fps,
                self.auto,
                self.battery,
                self.fit,
                self.hardware,
                self.decode,
                self.idle,
                file
            )
            .as_bytes(),
        );
    }
}

unsafe fn inactive() -> bool {
    use windows_sys::Win32::{
        System::SystemInformation::GetTickCount,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    };
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as _,
        dwTime: 0,
    };
    GetLastInputInfo(&mut info) != 0 && GetTickCount().wrapping_sub(info.dwTime) >= 300_000
}
unsafe fn canvas(parent: HWND, after: HWND) -> HWND {
    let layer = if after.is_null() { 0 } else { WS_EX_LAYERED };
    let h = CreateWindowExW(
        layer | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        w!("NrDesk.Canvas"),
        w!("NrDesk canvas"),
        WS_CHILD,
        0,
        0,
        1,
        1,
        parent,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );

    if layer != 0 && !h.is_null() {
        SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
    }
    h
}
unsafe fn run() {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let old = FindWindowW(CLASS, null());
    let arg = std::env::args_os().nth(1).unwrap_or_default();
    if !old.is_null() {
        if arg == "--quit" {
            PostMessageW(old, WM_CLOSE, 0, 0);
        } else if arg != "--tray" {
            PostMessageW(old, CMD, 110, 0);
        }
        return;
    }
    if arg == "--quit" {
        return;
    }
    let mut surface = desktop();
    if arg == "--tray" {
        for _ in 0..15 {
            if surface.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
            surface = desktop();
        }
    }
    let Some((mut parent, mut after)) = surface else {
        alert("Explorer desktop unavailable. Restart Explorer and try again.");
        return;
    };
    SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    // Ask Windows for energy-efficient scheduling. Keep normal timer resolution.
    let eco = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    };
    SetProcessInformation(
        GetCurrentProcess(),
        ProcessPowerThrottling,
        (&eco as *const PROCESS_POWER_THROTTLING_STATE).cast(),
        size_of::<PROCESS_POWER_THROTTLING_STATE>() as _,
    );
    let instance = GetModuleHandleW(null());
    let mut wc: WNDCLASSW = zeroed();
    wc.hInstance = instance;
    wc.lpszClassName = CLASS;
    wc.lpfnWndProc = Some(control);
    RegisterClassW(&wc);
    let owner = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        CLASS,
        w!("NrDesk"),
        WS_POPUP,
        0,
        0,
        0,
        0,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    wc.lpszClassName = w!("NrDesk.Canvas");
    wc.lpfnWndProc = Some(wall);
    RegisterClassW(&wc);
    let mut h = canvas(parent, after);
    if h.is_null() || owner.is_null() {
        alert("Could not attach to the Windows desktop.");
        return;
    }
    let mut tray: NOTIFYICONDATAW = zeroed();
    tray.cbSize = size_of::<NOTIFYICONDATAW>() as _;
    tray.hWnd = owner;
    tray.uID = 1;
    tray.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    tray.uCallbackMessage = TRAY;
    tray.hIcon = LoadImageW(
        instance,
        1usize as _,
        IMAGE_ICON,
        GetSystemMetrics(SM_CXSMICON),
        GetSystemMetrics(SM_CYSMICON),
        0,
    );
    let tip = wide("NrDesk • Click for wallpaper options");
    tray.szTip[..tip.len()].copy_from_slice(&tip);
    if Shell_NotifyIconW(NIM_ADD, &tray) == 0 {
        alert("Could not add the NrDesk tray icon.");
        return;
    }
    let settings = String::from_utf8(
        storage::bounded(&dir().join("settings.txt"), 131072).unwrap_or_default(),
    )
    .unwrap_or_default();
    let mut lines = settings.lines();
    let mut fields = lines.next().unwrap_or_default().split_whitespace();
    let theme = fields
        .next()
        .and_then(|s| s.parse().ok())
        .filter(|&n| n < 3)
        .unwrap_or(0);
    let fps = fields
        .next()
        .and_then(|s| s.parse().ok())
        .filter(|n| matches!(n, 4 | 8 | 16 | 30))
        .unwrap_or(8);
    let mut app = App {
        owner,
        h,
        theme,
        fps,
        auto: fields.next() != Some("false"),
        battery: fields.next() != Some("false"),
        startup: startup::enabled(),
        hardware: false,
        decode: false,
        idle: false,
        until: None,
        active_cache: None,
        manual: false,
        locked: false,
        screen_off: false,
        paused: false,
        tick: 0,
        deadline: Instant::now(),
        video: None,
        job: None,
        import: None,
        saved: library::list(),
        fit: fields
            .next()
            .and_then(|v| v.parse().ok())
            .filter(|&v| v < 3)
            .unwrap_or(0),
    };
    if fields.next() == Some("v2") {
        app.hardware = fields.next() == Some("true");
        app.decode = fields.next() == Some("true");
        app.idle = fields.next() == Some("true");
    }
    gpu::reset(app.hardware);
    let path = lines
        .next()
        .map(PathBuf::from)
        .filter(|p| app.saved.contains(p));
    app.load(path);
    place(h, parent, after);
    let focus_hook = coverage::watch(owner);
    SetTimer(owner, 1, 750, None);
    WTSRegisterSessionNotification(owner, 0);
    let notification = RegisterPowerSettingNotification(
        owner,
        &GUID_CONSOLE_DISPLAY_STATE,
        DEVICE_NOTIFY_WINDOW_HANDLE,
    );
    if arg != "--tray" {
        ui::show(&app);
    }
    let mut msg = zeroed();
    let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
    let mut retry_tray = false;
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if taskbar_created != 0 && msg.hwnd == owner && msg.message == taskbar_created {
            retry_tray = true;
            continue;
        }
        if msg.hwnd == owner && msg.message == WM_TIMER {
            if msg.wParam == 1 {
                // Explorer can rebuild its desktop while NrDesk is running.
                // Reuse the current decoded frame and keep the controller alive.
                if IsWindow(h) == 0 || GetParent(h) != parent {
                    KillTimer(owner, 2);
                    if let Some((p, a)) = desktop() {
                        let replacement = canvas(p, a);
                        if !replacement.is_null() {
                            if IsWindow(h) != 0
                                && GetWindowThreadProcessId(h, null_mut()) == GetCurrentThreadId()
                            {
                                DestroyWindow(h);
                            }
                            h = replacement;
                            app.h = h;
                            parent = p;
                            after = a;
                            place(h, parent, after);
                            app.refresh(true);
                            retry_tray = true;
                        }
                    }
                }
                if retry_tray {
                    retry_tray = Shell_NotifyIconW(NIM_MODIFY, &tray) == 0
                        && Shell_NotifyIconW(NIM_ADD, &tray) == 0;
                }
                if app.hardware && !gpu::enabled() {
                    app.hardware = false;
                    app.save();
                    ui::sync(&app);
                }
                app.check_job();
                app.refresh(false);
            } else if msg.wParam == 3 {
                KillTimer(owner, 3);
                app.refresh(false);
            } else if msg.wParam == 2 && !app.paused {
                app.tick = app.tick.wrapping_add(1);
                let result = VIEW.with_borrow_mut(|v| match v {
                    Some(Content::Video(p)) => p.advance(),
                    Some(Content::Art(s)) => {
                        s.frame(app.tick);
                        Ok(true)
                    }
                    None => Ok(false),
                });
                app.schedule();
                if matches!(result, Ok(false)) {
                    continue;
                }
                if result.is_err() {
                    app.load(None);
                    app.save();
                    alert("Video playback failed. Restored the landscape.");
                }
                InvalidateRect(h, null(), 0);
            }
        } else if msg.hwnd == owner && msg.message == CMD {
            let mut id = msg.wParam;
            if id == 100 {
                id = app.menu();
            }
            if app.import.is_some() && matches!(id,1..=4|200..) {
                continue;
            }
            match id {
                110 => {
                    ui::show(&app);
                    continue;
                }
                1..=3 => {
                    app.theme = id - 1;
                    app.load(None);
                }
                4 => {
                    if let Some(path) = choose(if ui::handle().is_null() {
                        owner
                    } else {
                        ui::handle()
                    }) {
                        app.load(Some(path));
                    }
                }
                120 => {
                    if app.import.is_none() {
                        app.delete_video(msg.lParam as usize);
                    }
                }
                200.. => {
                    let Some(path) = app.saved.get(id - 200).cloned() else {
                        continue;
                    };
                    if Some(&path) != app.video.as_ref() {
                        app.load(Some(path));
                    }
                }
                5 => {
                    if app.until.take().is_some() {
                        app.manual = false
                    } else {
                        app.manual = !app.manual
                    }
                }
                6 => app.auto = !app.auto,
                7 => app.battery = !app.battery,
                8 => {
                    if let Err(e) = startup::set(!app.startup) {
                        alert(&format!("Could not change Windows startup.\n{e}"))
                    }
                    app.startup = startup::enabled();
                    ui::sync(&app);
                    continue;
                }
                10 => {
                    app.hardware = !app.hardware;
                    gpu::reset(app.hardware);
                    InvalidateRect(h, null(), 0);
                }
                13 => app.idle = !app.idle,
                14 => {
                    app.manual = false;
                    app.until = if app.until.is_some() {
                        None
                    } else {
                        Some(Instant::now() + Duration::from_secs(900))
                    };
                }
                15 => app.decode = !app.decode,
                16 => {
                    if app.job.is_none() && app.import.is_none() && !ui::handle().is_null() && MessageBoxW(ui::handle(),w!("Clear unused playback caches? Saved videos and the current wallpaper will be kept."),w!("NrDesk"),MB_YESNO|MB_DEFBUTTON2|MB_ICONQUESTION)==IDYES {
                        let result = cache::clear_inactive(app.active_cache.as_deref());
                        let note=match result{Ok(bytes)=>format!("Freed {} MiB. Saved videos and the current wallpaper are unchanged.", bytes/1048576),Err(e)=>format!("Unable to clear cache. {e}")};
                        MessageBoxW(
                            ui::handle(),
                            wide(&note).as_ptr(),
                            w!("NrDesk"),
                            MB_OK | MB_ICONINFORMATION,
                        );
                    }
                    continue;
                }
                9 => break,
                24 | 28 | 36 | 50 | 70..=72 => {
                    let prev = (app.fps, app.fit);
                    if id >= 70 {
                        app.fit = id - 70
                    } else {
                        app.fps = id as u32 - 20
                    }
                    if prev != (app.fps, app.fit) && app.video.is_some() && app.import.is_none() {
                        app.load(app.video.clone());
                    }
                }
                102 => {
                    app.locked = msg.lParam != 0;
                    app.refresh(false);
                    continue;
                }
                103 => {
                    app.screen_off = msg.lParam != 0;
                    app.refresh(false);
                    continue;
                }
                101 => {
                    gpu::reset(app.hardware);
                    place(h, parent, after);
                    if app.video.is_some() && app.import.is_none() {
                        app.load(app.video.clone());
                    }
                    InvalidateRect(h, null(), 0);
                }
                _ => continue,
            }
            app.refresh(true);
            app.save();
        } else {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    if !ui::handle().is_null() {
        DestroyWindow(ui::handle());
    }
    coverage::unwatch(focus_hook);
    WTSUnRegisterSessionNotification(owner);
    if notification != 0 {
        UnregisterPowerSettingNotification(notification);
    }
    Shell_NotifyIconW(NIM_DELETE, &tray);
    gpu::reset(false);
    DestroyIcon(tray.hIcon);
    VIEW.set(None);
    DestroyWindow(h);
    DestroyWindow(owner);
}
fn main() {
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
        let hr = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        run();
        if hr >= 0 {
            CoUninitialize();
        }
    }
}
