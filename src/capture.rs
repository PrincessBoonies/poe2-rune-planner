//! One picture of a part of the screen. Called once per press of the read key, never on its own.
use crate::img::Img;
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::Gdi::*;

/// For tests without the game: RUNE_PLANNER_TEST_PICTURES names PNG files, separated by |, that are used one after the other.
pub fn test_picture() -> Option<Img> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let l = std::env::var("RUNE_PLANNER_TEST_PICTURES").ok()?;
    let l: Vec<&str> = l.split('|').collect();
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Img::from_png(&std::fs::read(l[n % l.len()]).ok()?).ok()
}

/// `x`, `y` are positions on the whole desktop.
pub fn grab(x: i32, y: i32, w: i32, h: i32) -> Option<Img> {
    if w < 200 || h < 200 {
        return None;
    }
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut i: BITMAPINFO = std::mem::zeroed();
        i.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let b = CreateDIBSection(dc, &i, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut o = None;
        if !b.is_null() {
            let old = SelectObject(dc, b);
            // without CAPTUREBLT: layered windows, like our own strip and labels, are left out
            if BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY) != 0 {
                GdiFlush();
                o = Some(Img::from_bgra(std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize), w as usize, h as usize));
            }
            SelectObject(dc, old);
            DeleteObject(b);
        }
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        o
    }
}
