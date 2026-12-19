use super::*;
mod editor;
use std::cell::Cell;
const WIDTH: i32 = 896;
const HEIGHT: i32 = 692;
const BG: u32 = 0x09090b;
const PANEL: u32 = 0x1c1c1e;
const TEXT: u32 = 0xfafafa;
const FAINT: u32 = 0xa5a5ad;
const GREEN: u32 = 0x32d74b;
type Area = (i32, i32, i32, i32);
const ADD: Area = (624, 27, 240, 52);
const PLAY: Area = (434, 388, 46, 46);
const PREV: Area = (782, 473, 36, 36);
const NEXT: Area = (828, 473, 36, 36);
fn tile(i: usize) -> Area {
    (32 + 212 * i as i32, 528, 196, 142)
}
fn segment(row: i32, i: usize) -> Area {
    let w = if row == 0 { 72 } else { 96 };
    (549 + i as i32 * w, 148 + row * 75, w - 2, 32)
}
fn buttons() -> Vec<(usize, Area)> {
    if EDIT.get() {
        return editor::buttons();
    }
    let mut list = vec![
        (4, ADD),
        (5, PLAY),
        (6, (536, 263, 312, 46)),
        (7, (536, 309, 312, 46)),
        (8, (536, 355, 312, 46)),
        (11, (536, 401, 312, 46)),
    ];
    for (i, id) in [24, 28, 36, 50, 70, 71, 72].into_iter().enumerate() {
        list.push((id, segment((i >= 4) as i32, i % 4)))
    }
    if PAGE.get() > 0 {
        list.push((90, PREV));
    }
    if (PAGE.get() + 1) * 4 < COUNT.get() {
        list.push((91, NEXT));
    }
    for i in 0..4 {
        if PAGE.get() * 4 + i < COUNT.get() {
            if PAGE.get() * 4 + i < COUNT.get() - 3 {
                let (x, y, w, _) = tile(i);
                list.push((92 + i, (x + w - 32, y + 114, 34, 32)));
            }
            list.push((80 + i, tile(i)))
        }
    }
    list
}
#[derive(PartialEq)]
struct Status {
    owner: HWND,
    theme: usize,
    fps: u32,
    video: Option<PathBuf>,
    saved: Vec<PathBuf>,
    manual: bool,
    paused: bool,
    auto: bool,
    battery: bool,
    startup: bool,
    hardware: bool,
    decode: bool,
    idle: bool,
    timed: bool,
    fit: usize,
    preparing: bool,
    importing: bool,
}
thread_local! {
 static EDIT:Cell<bool>=const{Cell::new(false)};
 static WINDOW:Cell<HWND>=const{Cell::new(null_mut())};
 static STATUS:RefCell<Option<Status>>=const{RefCell::new(None)};
 static FOCUS:Cell<usize>=const{Cell::new(0)};
 static PAGE:Cell<usize>=const{Cell::new(0)};
 static COUNT:Cell<usize>=const{Cell::new(0)};
 static IMAGES:RefCell<std::collections::HashMap<usize,Vec<u8>>>=RefCell::new(std::collections::HashMap::new());
}
impl Status {
    fn current(&self) -> usize {
        self.video
            .as_ref()
            .and_then(|v| self.saved.iter().position(|x| x == v))
            .unwrap_or(self.saved.len() + self.theme)
    }
    fn name(&self, index: usize) -> String {
        if let Some(p) = self.saved.get(index) {
            library::title(p)
        } else {
            NAMES[index - self.saved.len()].into()
        }
    }
}
pub fn handle() -> HWND {
    WINDOW.get()
}
pub unsafe fn sync(a: &App) {
    let h = handle();
    if h.is_null() {
        return;
    }
    let status = Status {
        owner: a.owner,
        theme: a.theme,
        fps: a.fps,
        video: a.video.clone(),
        saved: a.saved.clone(),
        manual: a.manual || a.until.is_some(),
        paused: a.paused,
        auto: a.auto,
        battery: a.battery,
        startup: a.startup,
        hardware: a.hardware,
        decode: a.decode,
        idle: a.idle,
        timed: a.until.is_some(),
        fit: a.fit,
        preparing: a.job.is_some(),
        importing: a.import.is_some(),
    };
    STATUS.with_borrow_mut(|old| {
        if old.as_ref() != Some(&status) {
            if old.as_ref().is_none_or(|v| {
                v.video != status.video || v.theme != status.theme || v.saved != status.saved
            }) {
                PAGE.set(status.current() / 4);
                COUNT.set(status.saved.len() + 3);
                IMAGES.with_borrow_mut(|cache| cache.clear());
            }
            *old = Some(status);
            InvalidateRect(h, null(), 0);
        }
    });
}
unsafe fn fonts(load: bool) {
    for name in ["Inter-Regular.ttf", "Inter-Bold.ttf", "Inter-SemiBold.ttf"] {
        let path = wide(&dir().join("assets/fonts").join(name).to_string_lossy());
        if load {
            AddFontResourceExW(path.as_ptr(), FR_PRIVATE, null());
        } else {
            RemoveFontResourceExW(path.as_ptr(), FR_PRIVATE, null());
        }
    }
}

pub unsafe fn show(a: &App) {
    let mut h = handle();
    if h.is_null() {
        let instance = GetModuleHandleW(null());
        let class = w!("NrDesk.Library");
        let mut wc: WNDCLASSW = zeroed();
        wc.lpszClassName = class;
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = instance;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = LoadIconW(instance, 1usize as _);
        RegisterClassW(&wc);
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let dpi = GetDpiForSystem();
        let mut area: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
        let scale = (dpi as f64 / 96.)
            .min((area.bottom - area.top - 84) as f64 / HEIGHT as f64)
            .min((area.right - area.left - 32) as f64 / WIDTH as f64);
        let mut r = RECT {
            left: 0,
            top: 0,
            right: (WIDTH as f64 * scale) as _,
            bottom: (HEIGHT as f64 * scale) as _,
        };
        AdjustWindowRectExForDpi(&mut r, style, 0, 0, dpi);
        let (cx, cy) = (r.right - r.left, r.bottom - r.top);
        h = CreateWindowExW(
            0,
            class,
            w!("NrDesk"),
            style,
            (area.left + area.right - cx) / 2,
            (area.top + area.bottom - cy) / 2,
            cx,
            cy,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            alert("Could not open wallpaper library.");
            return;
        }
        fonts(true);
        WINDOW.set(h);
        let dark = 1i32;
        DwmSetWindowAttribute(
            h,
            DWMWA_USE_IMMERSIVE_DARK_MODE as _,
            (&dark as *const i32).cast(),
            4,
        );
    }
    sync(a);
    ShowWindow(h, SW_RESTORE);
    SetForegroundWindow(h);
}
fn hit(x: i32, y: i32) -> usize {
    buttons()
        .iter()
        .find(|(_, (l, t, w, h))| x >= *l && x < l + w && y >= *t && y < t + h)
        .map_or(0, |b| b.0)
}
unsafe fn activate(id: usize) {
    if matches!(id, 11 | 12) {
        EDIT.set(id == 11);
        FOCUS.set(0);
        InvalidateRect(handle(), null(), 0);
        return;
    }
    if EDIT.get() && matches!(id, 90 | 91) {
        return;
    }
    STATUS.with_borrow(|s| {
        if let Some(s) = s {
            let id = match id {
                90 | 91 => {
                    let page = PAGE.get();
                    PAGE.set(if id == 90 {
                        page.saturating_sub(1)
                    } else {
                        (page + 1).min((COUNT.get() - 1) / 4)
                    });
                    IMAGES.with_borrow_mut(|c| c.clear());
                    InvalidateRect(handle(), null(), 0);
                    return;
                }
                92..=95 => {
                    let index = PAGE.get() * 4 + id - 92;
                    if !s.importing && index < s.saved.len() {
                        PostMessageW(s.owner, CMD, 120, index as isize);
                    }
                    return;
                }
                80..=83 => {
                    let index = PAGE.get() * 4 + id - 80;
                    if index >= COUNT.get() {
                        return;
                    }
                    if index < s.saved.len() {
                        200 + index
                    } else {
                        1 + index - s.saved.len()
                    }
                }
                _ => id,
            };
            if id != 0 {
                PostMessageW(s.owner, CMD, id, 0);
            }
        }
    });
}
unsafe extern "system" fn proc(h: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_DESTROY => {
            EDIT.set(false);
            fonts(false);
            IMAGES.with_borrow_mut(|c| c.clear());
            WINDOW.set(null_mut());
            STATUS.set(None);
            FOCUS.set(0);
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT | WM_PRINTCLIENT => {
            let mut ps = zeroed();
            let dc = if m == WM_PAINT {
                BeginPaint(h, &mut ps)
            } else {
                a as HDC
            };
            let mut r = zeroed();
            GetClientRect(h, &mut r);
            if r.right > 0 && r.bottom > 0 {
                let mem = CreateCompatibleDC(dc);
                let bitmap = CreateCompatibleBitmap(dc, r.right * 2, r.bottom * 2);
                let old = SelectObject(mem, bitmap);
                SetMapMode(mem, MM_ANISOTROPIC);
                SetWindowExtEx(mem, WIDTH, HEIGHT, null_mut());
                SetViewportExtEx(mem, r.right * 2, r.bottom * 2, null_mut());
                STATUS.with_borrow(|s| {
                    if let Some(s) = s {
                        draw(mem, s)
                    }
                });
                SetMapMode(mem, MM_TEXT);
                SetStretchBltMode(dc, HALFTONE);
                SetBrushOrgEx(dc, 0, 0, null_mut());
                StretchBlt(
                    dc,
                    0,
                    0,
                    r.right,
                    r.bottom,
                    mem,
                    0,
                    0,
                    r.right * 2,
                    r.bottom * 2,
                    SRCCOPY,
                );
                SelectObject(mem, old);
                DeleteObject(bitmap);
                DeleteDC(mem);
            }
            if m == WM_PAINT {
                EndPaint(h, &ps);
            }
            0
        }
        WM_MOUSEMOVE | WM_LBUTTONUP => {
            let mut r = zeroed();
            GetClientRect(h, &mut r);
            let x = b as i16 as i32 * WIDTH / r.right.max(1);
            let y = (b >> 16) as i16 as i32 * HEIGHT / r.bottom.max(1);
            let id = hit(x, y);
            if FOCUS.replace(id) != id {
                InvalidateRect(h, null(), 0);
            }
            if id != 0 {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            }
            if m == WM_LBUTTONUP {
                activate(id)
            }
            0
        }
        WM_MOUSEWHEEL => {
            activate(if (a >> 16) as i16 > 0 { 90 } else { 91 });
            0
        }
        WM_KEYDOWN => {
            match a {
                27 if EDIT.get() => activate(12),
                27 => {
                    DestroyWindow(h);
                }
                13 | 32 => activate(FOCUS.get()),
                9 | 37 | 38 | 39 | 40 => {
                    let buttons = buttons();
                    let n = buttons.len();
                    let prev = matches!(a, 37 | 38)
                        || (a == 9
                            && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(16)
                                < 0);
                    let i = buttons
                        .iter()
                        .position(|p| p.0 == FOCUS.get())
                        .map_or(0, |i| if prev { (i + n - 1) % n } else { (i + 1) % n });
                    FOCUS.set(buttons[i].0);
                    InvalidateRect(h, null(), 0);
                }
                _ => {}
            }
            0
        }
        _ => DefWindowProcW(h, m, a, b),
    }
}
fn rgb(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
unsafe fn block(dc: HDC, (x, y, w, h): Area, r: i32, c: u32) {
    let brush = CreateSolidBrush(rgb(c));
    let old = SelectObject(dc, brush);
    let pen = SelectObject(dc, GetStockObject(NULL_PEN));
    RoundRect(dc, x, y, x + w + 1, y + h + 1, r, r);
    SelectObject(dc, pen);
    SelectObject(dc, old);
    DeleteObject(brush);
}
unsafe fn label(
    dc: HDC,
    (x, y, w, h): Area,
    text: &str,
    size: i32,
    color: u32,
    bold: bool,
    center: bool,
) {
    let font = CreateFontW(
        -size,
        0,
        0,
        0,
        if bold && size >= 22 {
            700
        } else if bold {
            600
        } else {
            400
        },
        0,
        0,
        0,
        1,
        0,
        0,
        4,
        0,
        if bold && size < 22 {
            w!("Inter SemiBold")
        } else {
            w!("Inter")
        },
    );
    let old = SelectObject(dc, font);
    SetTextColor(dc, rgb(color));
    SetBkMode(dc, TRANSPARENT as _);
    let mut rect = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    DrawTextW(
        dc,
        wide(text).as_ptr(),
        -1,
        &mut rect,
        DT_SINGLELINE
            | DT_VCENTER
            | DT_END_ELLIPSIS
            | DT_NOPREFIX
            | if center { DT_CENTER } else { 0 },
    );
    SelectObject(dc, old);
    DeleteObject(font);
}

unsafe fn image(d: HDC, s: &Status, index: usize, (x, y, w, h): Area, r: i32) {
    IMAGES.with_borrow_mut(|cache| {
        let data = cache.entry(index).or_insert_with(|| {
            if let Some(path) = s.saved.get(index) {
                let bytes = storage::bounded(&library::poster(path), library::POSTER_BYTES)
                    .unwrap_or_default();
                if bytes.len() == library::POSTER_BYTES {
                    return bytes;
                }
                return Vec::new();
            }
            let mut scene = Scene::new(index - s.saved.len());
            scene.frame(24);
            scene.pixels.iter().flat_map(|x| x.to_le_bytes()).collect()
        });
        if data.is_empty() {
            block(d, (x, y, w, h), r, 0x29292d);
            return;
        }
        let (iw, ih) = if index < s.saved.len() {
            (640, 360)
        } else {
            (W as i32, H as i32)
        };
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as _,
            biWidth: iw,
            biHeight: -ih,
            biPlanes: 1,
            biBitCount: 32,
            ..zeroed()
        };
        let save = SaveDC(d);
        let mut pts = [POINT { x, y }, POINT { x: x + w, y: y + h }];
        LPtoDP(d, pts.as_mut_ptr(), 2);
        let radius = r * (pts[1].x - pts[0].x) / w;
        let clip = CreateRoundRectRgn(
            pts[0].x,
            pts[0].y,
            pts[1].x + 1,
            pts[1].y + 1,
            radius,
            radius,
        );
        SelectClipRgn(d, clip);
        DeleteObject(clip);
        SetStretchBltMode(d, HALFTONE);
        SetBrushOrgEx(d, 0, 0, null_mut());
        StretchDIBits(
            d,
            x,
            y,
            w,
            h,
            0,
            0,
            iw,
            ih,
            data.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        RestoreDC(d, save);
    });
}
unsafe fn line(d: HDC, x: i32, y: i32, x2: i32, y2: i32, width: i32, c: u32) {
    let pen = CreatePen(PS_SOLID, width, rgb(c));
    let prior = SelectObject(d, pen);
    MoveToEx(d, x, y, null_mut());
    LineTo(d, x2, y2);
    SelectObject(d, prior);
    DeleteObject(pen);
}
unsafe fn draw(d: HDC, s: &Status) {
    if EDIT.get() {
        editor::draw(d, s);
        return;
    }
    let focus = FOCUS.get();
    let current = s.current();
    let white = 0xffffff;
    let muted = 0x99999f;
    let blue = 0x409cff;
    block(d, (0, 0, WIDTH, HEIGHT), 0, BG);
    label(d, (32, 15, 585, 50), "Wallpapers", 36, TEXT, true, false);
    let count = s.saved.len();
    label(
        d,
        (33, 66, 570, 23),
        &format!(
            "{count} saved video{}  ·  3 built-in scenes",
            if count == 1 { "" } else { "s" }
        ),
        15,
        FAINT,
        false,
        false,
    );
    let add_color = if s.importing {
        0x303036
    } else if focus == 4 {
        0x339cff
    } else {
        0x007aff
    };
    block(d, ADD, 52, add_color);
    block(d, (641, 40, 26, 26), 26, white);
    line(d, 647, 53, 661, 53, 2, add_color);
    line(d, 654, 46, 654, 60, 2, add_color);
    label(
        d,
        (673, 27, 183, 52),
        if s.importing {
            "Saving Video…"
        } else {
            "Add Live Wallpaper"
        },
        17,
        white,
        true,
        true,
    );
    // Current wallpaper and playback transport.
    block(d, (32, 108, 470, 348), 44, PANEL);
    image(d, s, current, (32, 108, 470, 265), 44);
    let (state, c) = if s.importing {
        ("Saving video…", blue)
    } else if s.preparing {
        ("Preparing…", blue)
    } else if s.timed {
        ("Timed pause", muted)
    } else if s.manual {
        ("Paused", muted)
    } else if s.paused {
        ("Auto-paused", 0xffb340)
    } else {
        ("Playing", GREEN)
    };
    label(
        d,
        (52, 382, 370, 30),
        &s.name(current),
        21,
        TEXT,
        true,
        false,
    );
    block(d, (53, 426, 8, 8), 8, c);
    label(
        d,
        (70, 417, 340, 25),
        &format!(
            "{state}  ·  {} FPS  ·  {} × {}",
            s.fps,
            cache::dimensions().0,
            cache::dimensions().1
        ),
        14,
        FAINT,
        false,
        false,
    );
    block(d, PLAY, 46, if focus == 5 { white } else { 0xeaeaee });
    if s.manual {
        let pts = [
            POINT { x: 451, y: 401 },
            POINT { x: 451, y: 421 },
            POINT { x: 468, y: 411 },
        ];
        let brush = CreateSolidBrush(rgb(BG));
        let old = SelectObject(d, brush);
        Polygon(d, pts.as_ptr(), 3);
        SelectObject(d, old);
        DeleteObject(brush);
    } else {
        block(d, (449, 402, 6, 18), 4, BG);
        block(d, (459, 402, 6, 18), 4, BG);
    }
    block(d, (518, 108, 346, 348), 44, PANEL);
    for (row, title) in ["Frame Rate (FPS)", "Screen Fit"].iter().enumerate() {
        let y = 115 + row as i32 * 75;
        label(d, (547, y, 270, 26), title, 17, TEXT, true, false);
        block(d, (545, y + 29, 292, 40), 23, 0x303034);
        for i in 0..if row == 0 { 4 } else { 3 } {
            let (text, id, selected) = if row == 0 {
                let fps = [4, 8, 16, 30][i];
                (format!("{fps}"), 20 + fps, s.fps == fps as u32)
            } else {
                (["Fit", "Fill", "Stretch"][i].to_owned(), 70 + i, s.fit == i)
            };
            let rect = segment(row as i32, i);
            if selected || focus == id {
                block(d, rect, 17, if selected { 0x626266 } else { 0x434347 });
            }
            label(
                d,
                rect,
                &text,
                15,
                if selected { TEXT } else { 0xdcdce0 },
                true,
                true,
            );
        }
    }
    for (i, (id, name, on)) in [
        (6, "Pause When Covered", s.auto),
        (7, "Pause on Battery", s.battery),
        (8, "Start with Windows", s.startup),
        (11, "Playback Options", s.hardware),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 263 + 46 * i as i32;
        block(d, (546, y, 290, 1), 0, 0x38383a);
        label(
            d,
            (546, y, 232, 46),
            name,
            16,
            if focus == id { blue } else { TEXT },
            true,
            false,
        );
        if id == 11 {
            label(
                d,
                (748, y, 62, 46),
                if on { "GPU" } else { "CPU" },
                15,
                if on { GREEN } else { FAINT },
                true,
                true,
            );
            line(d, 821, y + 17, 827, y + 23, 2, FAINT);
            line(d, 827, y + 23, 821, y + 29, 2, FAINT);
            continue;
        }
        block(
            d,
            (788, y + 9, 49, 29),
            29,
            if on { GREEN } else { 0x48484a },
        );
        block(d, (if on { 811 } else { 791 }, y + 12, 23, 23), 23, white);
    }
    label(d, (32, 469, 420, 43), "My Library", 25, TEXT, true, false);
    let page = PAGE.get();
    let pages = COUNT.get().div_ceil(4);
    if pages > 1 {
        label(
            d,
            (696, 474, 78, 36),
            &format!("{} of {pages}", page + 1),
            14,
            FAINT,
            false,
            true,
        );
        for (i, rect) in [PREV, NEXT].iter().enumerate() {
            let enabled = if i == 0 { page > 0 } else { page + 1 < pages };
            block(d, *rect, 36, if focus == 90 + i { 0x464649 } else { PANEL });
            let x = rect.0 + 18;
            let dir = if i == 0 { -1 } else { 1 };
            let c = if enabled { TEXT } else { 0x515157 };
            line(d, x - dir * 3, 484, x + dir * 4, 491, 2, c);
            line(d, x + dir * 4, 491, x - dir * 3, 498, 2, c);
        }
    }
    for i in 0..4 {
        let index = page * 4 + i;
        if index >= COUNT.get() {
            break;
        }
        let (x, y, w, _) = tile(i);
        if current == index || focus == 80 + i {
            block(
                d,
                (x - 4, y - 4, w + 8, 118),
                35,
                if current == index { blue } else { 0x858589 },
            );
            block(d, (x - 2, y - 2, w + 4, 114), 32, BG);
        }
        image(d, s, index, (x, y, w, 110), 28);
        if current == index {
            block(d, (x + w - 34, y + 10, 24, 24), 24, blue);
            line(d, x + w - 28, y + 22, x + w - 24, y + 26, 2, white);
            line(d, x + w - 24, y + 26, x + w - 16, y + 18, 2, white);
        }
        let saved = index < s.saved.len();
        if saved {
            let tx = x + w - 16;
            let ty = y + 130;
            let red = if focus == 92 + i { 0xff6961 } else { 0xff504a };
            if focus == 92 + i {
                block(d, (tx - 15, ty - 15, 30, 30), 30, 0x3d1e21);
            }
            line(d, tx - 8, ty - 6, tx + 8, ty - 6, 2, red);
            line(d, tx - 3, ty - 9, tx + 3, ty - 9, 2, red);
            line(d, tx - 6, ty - 3, tx - 5, ty + 8, 2, red);
            line(d, tx + 6, ty - 3, tx + 5, ty + 8, 2, red);
            line(d, tx - 5, ty + 8, tx + 5, ty + 8, 2, red);
            line(d, tx - 2, ty - 2, tx - 2, ty + 5, 1, red);
            line(d, tx + 2, ty - 2, tx + 2, ty + 5, 1, red);
        }
        label(
            d,
            (x + 1, y + 117, if saved { w - 35 } else { w - 2 }, 26),
            &s.name(index),
            15,
            TEXT,
            true,
            false,
        );
    }
}
