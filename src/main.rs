//! Rune Planner for Path of Exile 2: windows, keys and the message loop.
//!
//! Nothing runs in the background: the program sleeps until a key is pressed or another window comes to the front.
//! One press of the read key takes one picture of the game. The program never presses keys, never moves the mouse
//! and never touches the game's memory or files (it only reads the log file to notice a new map).
#![windows_subsystem = "windows"]

use planner::app::{App, Tone};
use planner::capture;
use planner::config::{self, load_book, save_book, Config};
use planner::draw::{app_icon, wide, Canvas};
use planner::gamelog::GameLog;
use planner::img::{write_png, Img};
use planner::reader::Slot;
use planner::recipes::Table;
use planner::scan::{Eyes, Scan};
use planner::strip::{Detail, Drawn, Hit, Look, Painter};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DwmFlush, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "RunePlannerWindow";
/// the window with a title bar
const PANEL: &str = "RunePlannerPanel";
const M_FRONT: u32 = WM_APP + 1;
const M_TRAY: u32 = WM_APP + 2;
const M_SHOW: u32 = WM_APP + 3;
const M_TASKBAR: u32 = WM_APP + 4;
const M_PANEL: u32 = WM_APP + 5;
const T_LABELS: usize = 1;
const T_CLICK: usize = 2;
const T_LOG: usize = 3;
const T_BRIEF: usize = 4;
const T_BACK: usize = 5;

static MAIN: AtomicIsize = AtomicIsize::new(0);
static TASKBAR: AtomicU32 = AtomicU32::new(0);
/// the window that Windows reported last as being in front (only used in tests on an invisible desktop)
static REPORTED: AtomicIsize = AtomicIsize::new(0);
/// a change of the front window arrived while a menu was open
static MISSED: AtomicBool = AtomicBool::new(false);
/// the player clicked the program's own window
static CLICKED: AtomicBool = AtomicBool::new(false);
/// what the program's own window shows
static PANEL_PICTURE: Mutex<Option<Drawn>> = Mutex::new(None);

/// left, top, right, bottom on the desktop
type Area = [i32; 4];

unsafe extern "system" fn window_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        // a click must not take the keyboard away from the game
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_DISPLAYCHANGE => {
            PostMessageW(h, M_FRONT, 0, 0);
        }
        WM_ENDSESSION | WM_CLOSE => PostQuitMessage(0),
        // only menus and dialogs of Windows deliver it here, the main loop takes it before
        M_FRONT => MISSED.store(true, Relaxed),
        _ if m != 0 && m == TASKBAR.load(Relaxed) => {
            PostMessageW(h, M_TASKBAR, 0, 0);
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

/// The program's own window. Everything that needs the rest of the program is sent on to the main loop.
unsafe extern "system" fn panel_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let main = MAIN.load(Relaxed) as HWND;
    match m {
        WM_PAINT => {
            let mut p: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut p);
            if let Some(d) = PANEL_PICTURE.lock().unwrap().as_ref() {
                let c = &d.canvas;
                let mut i: BITMAPINFO = std::mem::zeroed();
                i.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: c.w, biHeight: -c.h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
                SetDIBitsToDevice(dc, 0, 0, c.w as u32, c.h as u32, 0, 0, 0, c.h as u32, c.px.as_ptr() as *const _, &i, DIB_RGB_COLORS);
            }
            EndPaint(h, &p);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        // closing the window ends the program
        WM_CLOSE => {
            PostQuitMessage(0);
            return 0;
        }
        // the keys belong to this program only while the game is in front
        WM_ACTIVATE => {
            if w & 0xFFFF != 0 {
                REPORTED.store(h as isize, Relaxed);
            }
            if w as u32 & 0xFFFF == WA_CLICKACTIVE {
                CLICKED.store(true, Relaxed);
            }
            PostMessageW(main, M_FRONT, 0, 0);
        }
        WM_DPICHANGED => {
            let r = &*(l as *const RECT);
            SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            PostMessageW(main, M_PANEL, 0, 0);
            return 0;
        }
        WM_SETCURSOR if l as u32 & 0xFFFF == HTCLIENT => {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            ScreenToClient(h, &mut p);
            SetCursor(LoadCursorW(null_mut(), if panel_hit(p.x, p.y).is_some() { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

fn panel_hit(x: i32, y: i32) -> Option<Hit> {
    let d = PANEL_PICTURE.lock().unwrap();
    d.as_ref()?.hits.iter().find(|(a, _)| x >= a[0] && y >= a[1] && x < a[2] && y < a[3]).map(|h| h.1)
}

unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
    REPORTED.store(h as isize, Relaxed);
    PostMessageW(MAIN.load(Relaxed) as HWND, M_FRONT, 0, 0);
}

fn new_window() -> HWND {
    unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            wide(CLASS).as_ptr(),
            wide("Rune Planner").as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    }
}

/// Show a finished picture in a window.
fn put(h: HWND, c: &Canvas, x: i32, y: i32) {
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut i: BITMAPINFO = std::mem::zeroed();
        i.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: c.w, biHeight: -c.h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let b = CreateDIBSection(dc, &i, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !b.is_null() {
            std::ptr::copy_nonoverlapping(c.px.as_ptr() as *const u8, bits as *mut u8, c.px.len() * 4);
            let old = SelectObject(dc, b);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            UpdateLayeredWindow(h, screen, &POINT { x, y }, &SIZE { cx: c.w, cy: c.h }, dc, &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA);
            SelectObject(dc, old);
            DeleteObject(b);
        }
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
    }
}

/// The program's own window, in the middle of the screen that the player is using. Not shown yet.
fn new_panel() -> HWND {
    unsafe {
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        let s = screen_at(p.x, p.y);
        let (x, y) = ((s[0] + s[2]) / 2, (s[1] + s[3]) / 2);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let h = CreateWindowExW(WS_EX_APPWINDOW, wide(PANEL).as_ptr(), wide("Rune Planner").as_ptr(), style, x, y, 100, 100, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        for (which, size) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            SendMessageW(h, WM_SETICON, which as usize, icon(GetSystemMetricsForDpi(size, GetDpiForWindow(h))) as isize);
        }
        // a dark title bar, in the colour of the window where Windows can do it
        for (what, v) in [(20, 1u32), (35, 0x001C1817)] {
            DwmSetWindowAttribute(h, what, &v as *const u32 as *const _, 4);
        }
        h
    }
}

fn show(h: HWND, on: bool) {
    unsafe { ShowWindow(h, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
}

/// Is this the window of Path of Exile 2?
fn is_game(h: HWND) -> bool {
    if h.is_null() {
        return false;
    }
    let (mut c, mut t) = ([0u16; 64], [0u16; 64]);
    let (n, k) = unsafe { (GetClassNameW(h, c.as_mut_ptr(), 64), GetWindowTextW(h, t.as_mut_ptr(), 64)) };
    let (c, t) = (String::from_utf16_lossy(&c[..n as usize]), String::from_utf16_lossy(&t[..k as usize]));
    match test_title() {
        Some(x) => t == x,
        None => c == "POEWindowClass" && t.starts_with("Path of Exile 2"),
    }
}

/// For tests without the game: the name of a window that stands for it.
fn test_title() -> Option<String> {
    std::env::var("RUNE_PLANNER_TEST_TITLE").ok()
}

/// The window that the player is using.
fn front_window() -> HWND {
    match (test_title(), std::env::var("RUNE_PLANNER_TEST_FRONT")) {
        (Some(_), Ok(_)) => unsafe {
            let f = GetForegroundWindow();
            if f.is_null() { REPORTED.load(Relaxed) as HWND } else { f }
        },
        (Some(_), _) => game_window(),
        _ => unsafe { GetForegroundWindow() },
    }
}

fn game_window() -> HWND {
    unsafe {
        let f = GetForegroundWindow();
        if is_game(f) {
            return f;
        }
        let mut h = null_mut();
        loop {
            h = FindWindowExW(null_mut(), h, null(), null());
            if h.is_null() || is_game(h) && IsWindowVisible(h) != 0 {
                return h;
            }
        }
    }
}

/// The picture area of a window.
fn client_area(h: HWND) -> Option<Area> {
    unsafe {
        let (mut r, mut p) = (std::mem::zeroed::<RECT>(), POINT { x: 0, y: 0 });
        if h.is_null() || GetClientRect(h, &mut r) == 0 || ClientToScreen(h, &mut p) == 0 || r.right < 200 || r.bottom < 200 {
            return None;
        }
        Some([p.x, p.y, p.x + r.right, p.y + r.bottom])
    }
}

/// The screen that holds a point.
fn screen_at(x: i32, y: i32) -> Area {
    unsafe {
        let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut i: MONITORINFO = std::mem::zeroed();
        i.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(m, &mut i);
        [i.rcMonitor.left, i.rcMonitor.top, i.rcMonitor.right, i.rcMonitor.bottom]
    }
}

struct Saved {
    picture: Img,
    notes: String,
}

/// Keeps the last readings on disk, on a thread of the lowest priority. Off unless the player sets `keep_readings`.
fn saver(dir: PathBuf, keep: usize) -> Option<SyncSender<Saved>> {
    if keep == 0 {
        return None;
    }
    let (send, get) = sync_channel::<Saved>(2);
    std::thread::spawn(move || {
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
        for s in get {
            let _ = std::fs::create_dir_all(&dir);
            let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
            unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
            let name = format!("{:04}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
            let _ = std::fs::write(dir.join(format!("{name}.txt")), s.notes.replace('\n', "\r\n"));
            let m = s.picture;
            let mut rgb = Vec::with_capacity(m.w * m.h * 3);
            for ((r, g), b) in m.r.iter().zip(&m.g).zip(&m.b) {
                rgb.extend_from_slice(&[*r, *g, *b]);
            }
            let _ = write_png(&dir.join(format!("{name}.png")), m.w, m.h, &rgb);
            // only files that this program wrote: a date as the name
            let ours = |p: &Path| p.file_stem().and_then(|n| n.to_str()).is_some_and(|n| n.len() == 19 && n.bytes().enumerate().all(|(i, c)| if matches!(i, 4 | 7) { c == b'-' } else if i == 10 { c == b' ' } else if matches!(i, 13 | 16) { c == b'.' } else { c.is_ascii_digit() }));
            for kind in ["png", "txt"] {
                let mut l: Vec<PathBuf> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == kind) && ours(p)).collect();
                l.sort();
                for p in l.iter().take(l.len().saturating_sub(keep)) {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
    });
    Some(send)
}

struct Ui {
    dir: PathBuf,
    cfg: Config,
    app: App,
    eyes: Eyes,
    painter: Painter,
    scale: f32,
    main: HWND,
    strip: HWND,
    strip_at: Area,
    strip_shown: bool,
    hits: Vec<([i32; 4], Hit)>,
    labels: Vec<HWND>,
    look: Look,
    /// the game is the window in front
    front: bool,
    game: Option<Area>,
    keys_on: bool,
    /// hidden with the show key
    hidden: bool,
    /// where the player is, from the log
    area: Option<(String, u32)>,
    /// the player is not in the map of the list
    away: bool,
    /// show a message although there is no list
    brief: bool,
    /// the click key is active
    clicking: bool,
    click_since: Option<Instant>,
    /// where the strip was taken with the mouse, and its place at that moment
    drag: Option<([i32; 2], Area)>,
    log: Option<GameLog>,
    save: Option<SyncSender<Saved>>,
    /// age of the settings file that is in use
    cfg_time: Option<std::time::SystemTime>,
    /// the program's own window, what it shows, and the button that Tab has reached
    panel: HWND,
    panel_shows: Option<(u32, bool, Option<usize>, [String; 3])>,
    panel_focus: Option<usize>,
    /// the button that the mouse went down on
    panel_down: Option<Hit>,
    /// the window that the player used last, apart from the taskbar
    used: HWND,
    /// the menu was closed just now: the keyboard goes back to that window
    back: Option<Instant>,
}

impl Ui {
    /// Use the settings file again after the player changed it.
    fn new_settings(&mut self) {
        let t = config::changed(&self.dir);
        if t == self.cfg_time {
            return;
        }
        self.cfg_time = t;
        let (c, bad) = Config::load(&self.dir);
        if c != self.cfg {
            self.keys(false);
            if c.use_log != self.cfg.use_log || c.game_folder != self.cfg.game_folder {
                self.log = if c.use_log { GameLog::find(&c.game_folder) } else { None };
            }
            if c.keep != self.cfg.keep {
                self.save = saver(self.dir.join("reads"), c.keep);
            }
            self.app.table.set_priority(&c.priority);
            self.app.replan();
            self.cfg = c;
            self.look.keys = std::array::from_fn(|i| self.cfg.keys[i].name.clone());
            (self.app.read_key, self.app.click_key) = (self.cfg.keys[0].name.clone(), self.cfg.keys[2].name.clone());
        }
        if let Some(b) = bad.first() {
            self.say(Tone::Problem, b, 20.0);
        }
    }

    /// The keys belong to this program only while the game is in front.
    fn keys(&mut self, on: bool) {
        if on == self.keys_on {
            return;
        }
        self.keys_on = on;
        let mut taken = Vec::new();
        for (i, k) in self.cfg.keys.iter().enumerate() {
            unsafe {
                if !on {
                    UnregisterHotKey(self.main, i as i32 + 1);
                } else if RegisterHotKey(self.main, i as i32 + 1, k.mods | MOD_NOREPEAT, k.code) == 0 {
                    taken.push(k.name.clone());
                }
            }
        }
        if !taken.is_empty() {
            let t = format!("Another program uses {}. Choose another key in settings.txt.", taken.join(" and "));
            self.say(Tone::Problem, &t, 20.0);
        }
    }

    fn say(&mut self, tone: Tone, text: &str, seconds: f32) {
        self.app.message = (tone, text.into());
        self.brief = true;
        unsafe { SetTimer(self.main, T_BRIEF, (seconds * 1000.0) as u32, None) };
    }

    /// Where the strip belongs: a corner, and whether it is the lower one.
    fn corner(&self) -> (i32, i32, bool) {
        if let Some((x, y)) = self.cfg.place {
            let s = screen_at(x - 20, y);
            // the saved screen may be gone
            if x - 20 >= s[0] && x <= s[2] + 20 && y >= s[1] && y <= s[3] {
                return (x, y, y > (s[1] + s[3]) / 2);
            }
        }
        let g = self.game.unwrap_or_else(|| screen_at(0, 0));
        let h = g[3] - g[1];
        (g[2] - h / 180, g[1] + h * 1050 / 1440, true)
    }

    fn on_other_screen(&self) -> bool {
        let (x, y, _) = self.corner();
        self.game.is_some_and(|g| screen_at(x - 20, y) != screen_at((g[0] + g[2]) / 2, (g[1] + g[3]) / 2))
    }

    fn redraw(&mut self) {
        // on another screen the strip is never in the way of the game's mouse
        let clickable = self.clicking || self.on_other_screen();
        if clickable != self.look.clickable {
            self.look.clickable = clickable;
            if !clickable {
                self.look.detail = None;
                self.drag = None;
            }
            unsafe {
                let e = GetWindowLongPtrW(self.strip, GWL_EXSTYLE);
                let t = WS_EX_TRANSPARENT as isize;
                SetWindowLongPtrW(self.strip, GWL_EXSTYLE, if clickable { e & !t } else { e | t });
            }
        }
        let list = !self.app.plan.rows.is_empty() && !self.away;
        let visible = if self.front || self.on_other_screen() { self.clicking || !self.hidden && (list || self.brief) } else { self.brief && !self.hidden };
        if visible {
            let (x, y, low) = self.corner();
            let s = screen_at(x - 20, y);
            let scale = ((s[3] - s[1]) as f32 / 1440.0 * self.cfg.size).max(0.7);
            if scale != self.scale {
                self.scale = scale;
                self.painter = Painter::new(scale);
            }
            if self.look.detail.is_some_and(|d| !self.app.plan.rows.iter().any(|r| r.place == d.place)) {
                self.look.detail = None;
            }
            let d = self.painter.strip(&self.app, &self.look);
            let (w, h) = (d.canvas.w, d.canvas.h);
            let left = (x - w).clamp(s[0], (s[2] - w).max(s[0]));
            let top = (if low { y - h } else { y }).clamp(s[1], (s[3] - h).max(s[1]));
            put(self.strip, &d.canvas, left, top);
            self.strip_at = [left, top, left + w, top + h];
            self.hits = d.hits;
        }
        if visible != self.strip_shown {
            self.strip_shown = visible;
            show(self.strip, visible);
        }
        // while a list is known, look every few seconds whether the player has left or entered its map
        unsafe {
            if self.log.is_some() && (!self.app.plan.rows.is_empty() || self.app.has_left()) {
                SetTimer(self.main, T_LOG, 5000, None);
            } else {
                KillTimer(self.main, T_LOG);
            }
        }
    }

    fn hide_labels(&mut self) {
        for &h in &self.labels {
            show(h, false);
        }
        unsafe { KillTimer(self.main, T_LABELS) };
    }

    /// Notice a new map.
    fn check_map(&mut self) {
        let Some(k) = self.log.as_mut().and_then(|l| l.check()) else { return };
        if self.area.as_ref() == Some(&k) {
            return;
        }
        self.area = Some(k.clone());
        // hideouts and towns have seed 1: keep the list, but do not show it there
        self.away = k.1 <= 1;
        self.app.enter(Some(k));
        self.look.detail = None;
        self.hide_labels();
        self.redraw();
    }

    fn read(&mut self) {
        let f = front_window();
        let Some(g) = client_area(f).filter(|_| is_game(f)) else { return };
        self.game = Some(g);
        self.check_map();
        self.away = false;
        self.hidden = false;
        // Windows puts our own windows into the picture too. The labels lie beside the bars and icons: they have to go first.
        if self.labels.iter().any(|&h| unsafe { IsWindowVisible(h) } != 0) {
            self.hide_labels();
            unsafe { DwmFlush() };
        }
        let start = Instant::now();
        let picture = if test_title().is_some() { capture::test_picture() } else { capture::grab(g[0], g[1], g[2] - g[0], g[3] - g[1]) };
        let Some(mut m) = picture else {
            self.say(Tone::Problem, "Could not take a picture of the game", 6.0);
            self.redraw();
            return;
        };
        // the strip stays where it is and is painted over in the picture
        let s = self.strip_at;
        let own = [s[0] - g[0], s[1] - g[1], s[2] - g[0], s[3] - g[1]];
        let own = Some(own).filter(|a| self.strip_shown && a[2] > 0 && a[3] > 0 && a[0] < m.w as i32 && a[1] < m.h as i32);
        if let Some(a) = own {
            m.blank(a);
        }
        let taken = start.elapsed();
        let scan = self.eyes.look(&m, &self.app.table, own);
        let labels = self.app.read(&scan, (g[3] - g[1]) as f64 / 1440.0);
        let read = start.elapsed();
        if self.app.learned {
            self.app.learned = false;
            save_book(&self.dir, &self.app.table, &self.app.book);
        }
        if self.app.plan.rows.is_empty() {
            self.brief = true;
            unsafe { SetTimer(self.main, T_BRIEF, 7000, None) };
        }
        self.redraw();
        if self.cfg.label_seconds > 0.0 {
            for (i, t) in labels.iter().enumerate() {
                let (c, x, y) = self.painter.tag(t);
                if self.labels.len() <= i {
                    self.labels.push(new_window());
                }
                let x = (x + g[0]).clamp(g[0], (g[2] - c.w).max(g[0]));
                let y = (y + g[1]).clamp(g[1], (g[3] - c.h).max(g[1]));
                put(self.labels[i], &c, x, y);
                show(self.labels[i], true);
            }
            unsafe { SetTimer(self.main, T_LABELS, (self.cfg.label_seconds * 1000.0) as u32, None) };
        }
        // the picture is thrown away here, unless the player asked to keep the last ones
        if let Some(s) = &self.save {
            // skipped when the disk is still busy with the last ones
            let _ = s.try_send(Saved { picture: m, notes: self.notes(&scan, taken, read, start.elapsed()) });
        }
    }

    fn notes(&self, s: &Scan, taken: Duration, read: Duration, all: Duration) -> String {
        let ms = |d: Duration| d.as_secs_f64() * 1e3;
        let t = &self.app.table;
        let names = |v: &[u8]| v.iter().map(|&x| t.rune[x as usize]).collect::<Vec<_>>().join("+");
        let mut o = format!(
            "{}\npicture {:.1} ms, reading {:.1} ms (scale {:.1}, bars {:.1}, map {:.1}, list {:.1}), all {:.1} ms\nevidence {:.2} second best {:.2}, refused {}\n{} runes on the last Remnant: {}\n",
            self.app.message.1,
            ms(taken),
            ms(read - taken),
            s.ms[0],
            s.ms[1],
            s.ms[2],
            s.ms[3],
            ms(all),
            self.app.dig.tracker.evidence.0,
            self.app.dig.tracker.evidence.1,
            self.app.refused,
            self.app.plan.total,
            names(&planner::plan::runes_of(self.app.plan.runes))
        );
        for r in &self.app.plan.rows {
            let bar: Vec<&str> = r.slots.iter().map(|s| match s { Slot::Empty => "-", Slot::Unknown => "?", Slot::Rune(r) => t.rune[*r as usize] }).collect();
            o += &format!("#{} {:?}{}{} {} crowns {:b}: {} (row {}) adds {}\n", r.no, r.state, if r.last { " LAST" } else { "" }, if r.replaced { " replaced" } else { "" }, bar.join("/"), r.crowns, r.pick.map_or("-", |k| &t.list[k].name), r.list_row, names(&r.adds));
        }
        o + "\nseen in the picture:\n" + &s.notes.join("\n") + "\n"
    }

    fn set_clicking(&mut self, on: bool) {
        self.clicking = on;
        if !on {
            self.mouse_up();
        }
        self.redraw();
    }

    fn key(&mut self, id: usize) {
        match id {
            1 => self.read(),
            2 => {
                self.hidden = self.strip_shown;
                if self.hidden {
                    self.hide_labels();
                } else if self.app.plan.rows.is_empty() {
                    self.brief = true;
                    unsafe { SetTimer(self.main, T_BRIEF, 7000, None) };
                }
                self.away &= self.hidden;
                self.redraw();
            }
            3 if self.clicking => self.set_clicking(false),
            3 => {
                self.click_since = Some(Instant::now());
                self.set_clicking(true);
                unsafe { SetTimer(self.main, T_CLICK, 30, None) };
            }
            _ => {}
        }
    }

    /// Held: active while the key is down. Tapped: active until the next tap.
    fn click_key_timer(&mut self) {
        let down = unsafe { GetAsyncKeyState(self.cfg.keys[2].code as i32) } < 0;
        if down {
            return;
        }
        unsafe { KillTimer(self.main, T_CLICK) };
        if self.click_since.take().is_some_and(|t| t.elapsed() > Duration::from_millis(400)) {
            self.set_clicking(false);
        }
    }

    fn front(&mut self) {
        let f = front_window();
        let handed = self.back.is_some() && (f == self.panel || f == self.main);
        if !f.is_null() && !is_taskbar(f) && !handed {
            self.used = f;
        }
        let was = std::mem::replace(&mut self.front, is_game(f));
        if was && !self.front {
            // messages belong to the game, not to the next program
            self.brief = false;
        }
        let g = if self.front { f } else { game_window() };
        self.game = client_area(g);
        if self.front {
            self.new_settings();
        }
        self.keys(self.front);
        if !self.front {
            self.hide_labels();
            if self.clicking {
                self.set_clicking(false);
            }
            if g.is_null() {
                // the game was closed
                self.away = true;
            }
        } else {
            self.check_map();
        }
        self.redraw();
        self.draw_panel();
    }

    /// Draw the program's own window again if something in it has changed.
    fn draw_panel(&mut self) {
        let dpi = unsafe { GetDpiForWindow(self.panel) }.max(48);
        let now = (dpi, self.game.is_some(), self.panel_focus, self.look.keys.clone());
        if self.panel_shows.as_ref() == Some(&now) {
            return;
        }
        let d = Painter::plain(dpi as f32 / 96.0).window(&self.look, now.1, now.2);
        let (w, h) = (d.canvas.w, d.canvas.h);
        *PANEL_PICTURE.lock().unwrap() = Some(d);
        unsafe {
            let (mut r, mut old) = (RECT { left: 0, top: 0, right: w, bottom: h }, std::mem::zeroed::<RECT>());
            AdjustWindowRectExForDpi(&mut r, GetWindowLongPtrW(self.panel, GWL_STYLE) as u32, 0, WS_EX_APPWINDOW, dpi);
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            GetWindowRect(self.panel, &mut old);
            // the first time around the middle that it was made at
            let (x, y) = if self.panel_shows.is_none() { (old.left - w / 2, old.top - h / 2) } else { (old.left, old.top) };
            if IsIconic(self.panel) == 0 {
                SetWindowPos(self.panel, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            InvalidateRect(self.panel, null(), 0);
        }
        self.panel_shows = Some(now);
    }

    fn show_panel(&mut self) {
        self.draw_panel();
        unsafe {
            ShowWindow(self.panel, if IsIconic(self.panel) != 0 { SW_RESTORE } else { SW_SHOW });
            SetForegroundWindow(self.panel);
        }
    }

    fn panel_do(&self, hit: Hit) {
        match hit {
            Hit::Settings => self.open(&self.dir.join("settings.txt")),
            Hit::HowTo => {
                let t = self.dir.join("How to use.txt");
                self.open(if t.exists() { &t } else { &self.dir });
            }
            Hit::Exit => unsafe { PostQuitMessage(0) },
            _ => {}
        }
    }

    /// Tab goes from button to button, Enter and Space press one.
    fn panel_key(&mut self, key: u16) {
        let hits: Vec<Hit> = PANEL_PICTURE.lock().unwrap().iter().flat_map(|d| d.hits.iter().map(|h| h.1)).collect();
        match key {
            VK_TAB if !hits.is_empty() => {
                let back = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
                self.panel_focus = Some(match self.panel_focus {
                    None if !back => 0,
                    None => hits.len() - 1,
                    Some(i) => (i + if back { hits.len() - 1 } else { 1 }) % hits.len(),
                });
                self.draw_panel();
            }
            VK_RETURN | VK_SPACE => {
                if let Some(&h) = self.panel_focus.and_then(|i| hits.get(i)) {
                    self.panel_do(h);
                }
            }
            _ => {}
        }
    }

    fn open(&self, what: &Path) {
        if test_title().is_some() {
            // nothing may appear on the screen while tests run
            let _ = std::fs::write(self.dir.join("opened.txt"), what.to_string_lossy().as_bytes());
            return;
        }
        unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&what.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL) };
    }

    fn click(&mut self, x: i32, y: i32) {
        let Some(hit) = self.hits.iter().rev().find(|(a, _)| x >= a[0] && y >= a[1] && x < a[2] && y < a[3]).map(|h| h.1) else { return };
        let d = self.look.detail;
        let place = d.map_or(usize::MAX, |d| d.place);
        match hit {
            Hit::Drag => {
                unsafe { SetCapture(self.strip) };
                self.drag = Some(([x, y], self.strip_at));
                return;
            }
            Hit::Undo => self.app.undo(),
            Hit::New => self.app.clear(),
            Hit::Settings | Hit::HowTo | Hit::Exit => self.panel_do(hit),
            Hit::Open(p) => self.look.detail = Some(Detail { place: p, page: 0, slot: None }),
            Hit::Skip(p) => self.app.wish(p, |w| w.skip = !w.skip),
            Hit::Last(p) => {
                let on = self.app.dig.force_last == Some(p);
                self.app.force_last(if on { None } else { Some(p) });
            }
            Hit::Back => self.look.detail = d.filter(|d| d.slot.is_some()).map(|d| Detail { slot: None, ..d }),
            Hit::Forget => {
                self.app.forget(place);
                self.look.detail = None;
            }
            Hit::Auto => self.app.wish(place, |w| w.lock = None),
            Hit::Slot(i) => self.look.detail = d.map(|d| Detail { slot: if d.slot == Some(i) { None } else { Some(i) }, ..d }),
            Hit::Crown(i) => self.app.toggle_crown(place, i),
            Hit::Rune(r) => {
                if let Some(i) = d.and_then(|d| d.slot) {
                    self.app.set_slot(place, i, Slot::Rune(r));
                }
                self.look.detail = d.map(|d| Detail { slot: None, ..d });
            }
            Hit::Pick(k) => self.app.wish(place, |w| w.lock = if w.lock == Some(k) { None } else { Some(k) }),
            Hit::Star(k) => {
                self.app.book.always[k] ^= true;
                save_book(&self.dir, &self.app.table, &self.app.book);
                self.app.replan();
            }
            Hit::Page(n) => self.look.detail = d.map(|d| Detail { page: d.page.saturating_add_signed(n as isize), ..d }),
        }
        self.redraw();
    }

    /// `x`, `y` are inside the strip, which moves along.
    fn mouse_move(&mut self, x: i32, y: i32) {
        let Some((from, _)) = self.drag else { return };
        let (dx, dy) = (x - from[0], y - from[1]);
        let a = &mut self.strip_at;
        *a = [a[0] + dx, a[1] + dy, a[2] + dx, a[3] + dy];
        unsafe { SetWindowPos(self.strip, null_mut(), a[0], a[1], 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
    }

    fn mouse_up(&mut self) {
        let Some((_, old)) = self.drag.take() else { return };
        unsafe { ReleaseCapture() };
        let a = self.strip_at;
        if (a[0] - old[0]).abs() + (a[1] - old[1]).abs() >= 4 {
            let s = screen_at((a[0] + a[2]) / 2, (a[1] + a[3]) / 2);
            // keep the edge that is closer to the middle of the screen free to grow
            let mid = (s[1] + s[3]) / 2;
            let y = if a[1] + a[3] > 2 * mid { a[3].clamp(mid + 1, s[3]) } else { a[1].clamp(s[1], mid) };
            self.cfg.save_place(&self.dir, Some((a[2].clamp(s[0] + a[2] - a[0], s[2]), y)));
            self.cfg_time = config::changed(&self.dir);
        }
        self.redraw();
    }

    fn tray(&self, what: u32) {
        unsafe {
            let mut n: NOTIFYICONDATAW = std::mem::zeroed();
            n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            n.hWnd = self.main;
            n.uID = 1;
            n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            n.uCallbackMessage = M_TRAY;
            let tip = wide("Rune Planner for Path of Exile 2");
            n.szTip[..tip.len()].copy_from_slice(&tip);
            if what == NIM_ADD {
                n.hIcon = icon(GetSystemMetrics(SM_CXSMICON));
            }
            Shell_NotifyIconW(what, &n);
        }
    }

    fn tray_menu(&mut self) {
        unsafe {
            let m = CreatePopupMenu();
            for (id, t) in [(1, "Open Rune Planner"), (2, "Open the folder"), (3, "Strip back to its normal place"), (4, "Exit")] {
                AppendMenuW(m, MF_STRING, id, wide(t).as_ptr());
            }
            SetMenuDefaultItem(m, 1, 0);
            AppendMenuW(m, MF_SEPARATOR, 0, null());
            // GGG wants the second line to be visible in every public tool
            for t in [concat!("Rune Planner ", env!("CARGO_PKG_VERSION")), "This product isn't affiliated with or endorsed by Grinding Gear Games in any way."] {
                AppendMenuW(m, MF_STRING | MF_GRAYED, 0, wide(t).as_ptr());
            }
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            SetForegroundWindow(self.main);
            let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, self.main, null());
            DestroyMenu(m);
            match id {
                1 => self.show_panel(),
                2 => self.open(&self.dir),
                3 => {
                    self.cfg.save_place(&self.dir, None);
                    self.welcome();
                }
                4 => PostQuitMessage(0),
                _ => {}
            }
            if id == 0 || id == 3 {
                CLICKED.store(false, Relaxed);
                self.back = Some(Instant::now());
                self.give_back();
            }
        }
    }

    /// The menu needed the keyboard. Now the window that had it before gets it back, or the next keys would go nowhere.
    /// Windows may hand it to the program's own window instead, so this goes on for a moment.
    fn give_back(&mut self) {
        unsafe {
            let f = GetForegroundWindow();
            let ours = f.is_null() || f == self.main || f == self.panel;
            let late = self.back.is_none_or(|t| t.elapsed() > Duration::from_millis(600));
            if late || !ours || CLICKED.load(Relaxed) || IsWindow(self.used) == 0 {
                KillTimer(self.main, T_BACK);
                self.back = None;
                // what the player uses from now on
                self.front();
                return;
            }
            if f != self.used {
                SetForegroundWindow(self.used);
            }
            SetTimer(self.main, T_BACK, 50, None);
        }
    }

    fn welcome(&mut self) {
        self.hidden = false;
        self.away = false;
        let k = &self.cfg.keys[0].name;
        let t = if self.game.is_some() { format!("Ready. Press {k} in the game when you see a Remnant bar.") } else { format!("Ready. Start the game, then press {k} when you see a Remnant bar.") };
        self.say(Tone::Info, &t, 9.0);
        self.redraw();
    }
}

/// Does this window belong to the taskbar, the field with the hidden icons or the start menu?
fn is_taskbar(h: HWND) -> bool {
    let mut c = [0u16; 64];
    let n = unsafe { GetClassNameW(h, c.as_mut_ptr(), 64) };
    matches!(String::from_utf16_lossy(&c[..n as usize]).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow" | "TopLevelWindowForOverflowXamlIsland" | "XamlExplorerHostIslandWindow" | "Windows.UI.Core.CoreWindow")
}

/// The program's icon in the wanted size.
fn icon(n: i32) -> HICON {
    let n = n.max(16);
    let c = app_icon(n);
    unsafe {
        let color = CreateBitmap(n, n, 1, 32, c.px.as_ptr() as *const _);
        let mask = CreateBitmap(n, n, 1, 1, vec![0u8; (n * n) as usize].as_ptr() as *const _);
        let i = CreateIconIndirect(&ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color });
        DeleteObject(color);
        DeleteObject(mask);
        i
    }
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // the game always comes first
        SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
        CreateMutexW(null(), 1, wide(&format!("RunePlannerForPoe2{}", test_title().unwrap_or_default())).as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // it runs already: let that one show its window
            let h = FindWindowW(wide(CLASS).as_ptr(), wide("Rune Planner main").as_ptr());
            let mut id = 0;
            GetWindowThreadProcessId(h, &mut id);
            AllowSetForegroundWindow(id);
            PostMessageW(h, M_SHOW, 0, 0);
            return;
        }
        let name = wide(CLASS);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: GetModuleHandleW(null()), hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: name.as_ptr(), ..std::mem::zeroed() });
        let name = wide(PANEL);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(panel_proc), hInstance: GetModuleHandleW(null()), lpszClassName: name.as_ptr(), ..std::mem::zeroed() });
        TASKBAR.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Relaxed);
    }
    let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default();
    // if the program ever stops by itself, the reason is in a file
    let at = dir.join("error.txt");
    std::panic::set_hook(Box::new(move |p| {
        let _ = std::fs::write(&at, format!("Rune Planner {} stopped: {p}\r\n", env!("CARGO_PKG_VERSION")));
    }));
    let (cfg, bad) = Config::load(&dir);
    let mut table = Table::new();
    table.set_priority(&cfg.priority);
    let book = load_book(&dir, &table);
    let main = new_window();
    unsafe { SetWindowTextW(main, wide("Rune Planner main").as_ptr()) };
    MAIN.store(main as isize, Relaxed);
    let mut ui = Ui {
        log: if cfg.use_log { GameLog::find(&cfg.game_folder) } else { None },
        save: saver(dir.join("reads"), cfg.keep),
        look: Look { keys: std::array::from_fn(|i| cfg.keys[i].name.clone()), ..Default::default() },
        app: App::new(table, book),
        eyes: Eyes::new(),
        painter: Painter::new(1.0),
        scale: 1.0,
        main,
        strip: new_window(),
        strip_at: [0; 4],
        strip_shown: false,
        hits: Vec::new(),
        labels: Vec::new(),
        front: false,
        game: None,
        keys_on: false,
        hidden: false,
        area: None,
        away: false,
        brief: false,
        clicking: false,
        click_since: None,
        drag: None,
        cfg_time: config::changed(&dir),
        panel: new_panel(),
        panel_shows: None,
        panel_focus: None,
        panel_down: None,
        used: null_mut(),
        back: None,
        dir,
        cfg,
    };
    (ui.app.read_key, ui.app.click_key) = (ui.cfg.keys[0].name.clone(), ui.cfg.keys[2].name.clone());
    ui.tray(NIM_ADD);
    ui.front();
    unsafe { ShowWindow(ui.panel, SW_SHOWDEFAULT) };
    if let Some(b) = bad.first() {
        ui.say(Tone::Problem, b, 20.0);
        ui.redraw();
    }
    unsafe {
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, null_mut(), Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            let (on_strip, on_panel) = (m.hwnd == ui.strip, m.hwnd == ui.panel);
            let (x, y) = ((m.lParam & 0xFFFF) as i16 as i32, (m.lParam >> 16 & 0xFFFF) as i16 as i32);
            match m.message {
                WM_HOTKEY => ui.key(m.wParam),
                M_FRONT => ui.front(),
                M_SHOW => ui.show_panel(),
                M_PANEL => ui.draw_panel(),
                M_TASKBAR => ui.tray(NIM_ADD),
                M_TRAY if m.lParam as u32 == WM_LBUTTONUP => ui.show_panel(),
                M_TRAY if m.lParam as u32 == WM_RBUTTONUP => ui.tray_menu(),
                WM_TIMER if m.hwnd == main => match m.wParam {
                    T_LABELS => ui.hide_labels(),
                    T_CLICK => ui.click_key_timer(),
                    T_LOG => ui.check_map(),
                    T_BACK => ui.give_back(),
                    T_BRIEF => {
                        KillTimer(main, T_BRIEF);
                        ui.brief = false;
                        ui.redraw();
                    }
                    _ => {}
                },
                WM_LBUTTONDOWN if on_panel => ui.panel_down = panel_hit(x, y),
                WM_LBUTTONUP if on_panel => {
                    if let Some(h) = ui.panel_down.take().filter(|h| panel_hit(x, y) == Some(*h)) {
                        ui.panel_do(h);
                    }
                }
                WM_KEYDOWN if on_panel => ui.panel_key(m.wParam as u16),
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if on_strip => ui.click(x, y),
                WM_MOUSEMOVE if on_strip => ui.mouse_move(x, y),
                WM_LBUTTONUP if on_strip => ui.mouse_up(),
                WM_MOUSEWHEEL if on_strip && ui.look.detail.is_some() => {
                    let up = (m.wParam >> 16) as u16 as i16 > 0;
                    ui.look.detail = ui.look.detail.map(|d| Detail { page: d.page.saturating_add_signed(if up { -1 } else { 1 }), ..d });
                    ui.redraw();
                }
                _ => {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            if MISSED.swap(false, Relaxed) {
                ui.front();
            }
        }
    }
    ui.tray(NIM_DELETE);
}
