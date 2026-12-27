//! Native Windows window and event routing. Hardware mode waits for messages.
mod draw;
mod paint;
mod panel;
mod theme;

use crate::{
    device::{self, Side},
    profile::{Profile, color, hex},
    session::{BUTTON_NAMES, Event, Session},
};
use draw::{Font, px};
use std::{cell::RefCell, error::Error, ptr::null_mut};
use theme::{Palette, Theme};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::Console::{FreeConsole, GetConsoleProcessList},
        UI::{
            HiDpi::GetDpiForSystem,
            Input::KeyboardAndMouse::{EnableWindow, GetCapture, ReleaseCapture, SetCapture},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const W: i32 = 740;
const H: i32 = 512;
const CLASS: PCWSTR = w!("M55Control");
const ACTION: u32 = WM_APP + 1;
const DEVICE: usize = 10;
const SOFTWARE: usize = 11;
const DARK: usize = 12;
const LIGHT: usize = 13;
const LOW: usize = 14;
const HIGH: usize = 15;
const LOCK: usize = 16;
const LEFT: usize = 17;
const RIGHT: usize = 18;
const LEVEL: usize = 19;
const SET: usize = 20;
const REFRESH: usize = 21;
const APPLY: usize = 22;
const START: usize = 23;
const PICK: usize = 24;
const FIELD: usize = 30;
const LOGO: usize = FIELD + 11;
const SLIDER_X: i32 = 302;
const SLIDER_W: i32 = 212;

#[derive(Default)]
struct View {
    dpi: i32,
    theme: Theme,
    software: bool,
    focus: usize,
    keyboard: bool,
    message: String,
    error: bool,
    stage: Option<u16>,
    stored: bool,
    live: Option<[u16; 2]>,
    side: Option<Side>,
    indicator: u32,
    level: u16,
    unlocked: bool,
    running: bool,
    monitor: Option<usize>,
    colors: [Option<u32>; 6],
    pressed: u8,
    counts: [u32; 8],
}

// Callbacks paint only UI state. Never hold a mutable borrow across Win32 calls.
thread_local! { static VIEW:RefCell<View> = RefCell::new(View::default()); }
fn edit(f: impl FnOnce(&mut View)) {
    VIEW.with_borrow_mut(f)
}
fn view<T>(f: impl FnOnce(&View) -> T) -> T {
    VIEW.with_borrow(f)
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn text(hwnd: HWND) -> String {
    let mut buffer = [0; 64];
    let len = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..len as usize])
}
fn child(window: HWND, id: usize) -> HWND {
    unsafe { GetDlgItem(window, id as i32) }
}
fn update(window: HWND, id: usize, s: &str) {
    unsafe {
        SetWindowTextW(child(window, id), wide(s).as_ptr());
    }
}
fn rgb([r, g, b]: [u8; 3]) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}
fn repaint(window: HWND) {
    unsafe {
        RedrawWindow(
            window,
            null_mut(),
            null_mut(),
            RDW_INVALIDATE | RDW_ALLCHILDREN,
        );
    }
}

fn edit_changed(window: HWND, id: usize, code: u32) {
    match code {
        EN_SETFOCUS => edit(|v| v.focus = id),
        EN_KILLFOCUS => edit(|v| v.focus = 0),
        EN_CHANGE => {
            let value = text(child(window, id));
            if id == LEVEL {
                if let Ok(n) = value.parse::<u16>() {
                    edit(|v| v.level = n.min(100));
                }
            } else if (FIELD..=LOGO).contains(&id) && (id - FIELD) % 2 == 1 {
                edit(|v| v.colors[(id - FIELD) / 2] = color(&value).ok().map(rgb));
            }
        }
        _ => return,
    }
    unsafe {
        if id == LEVEL {
            let dpi = view(|v| v.dpi);
            let r = RECT {
                left: px(290, dpi),
                top: px(390, dpi),
                right: px(618, dpi),
                bottom: px(440, dpi),
            };
            InvalidateRect(window, &r, 0);
        } else {
            InvalidateRect(window, null_mut(), 0);
        }
    }
}

fn percent(x: i32) -> i32 {
    ((x - SLIDER_X).clamp(0, SLIDER_W) * 100 + SLIDER_W / 2) / SLIDER_W
}

fn slider(window: HWND, msg: u32, lp: LPARAM) {
    let (dpi, available) = view(|v| (v.dpi, !v.software && v.side.is_some()));
    if !available {
        return;
    }
    let x = (lp as i16 as i32) * 96 / dpi;
    let y = ((lp >> 16) as i16 as i32) * 96 / dpi;
    unsafe {
        if msg == WM_LBUTTONDOWN
            && (SLIDER_X - 9..=SLIDER_X + SLIDER_W + 9).contains(&x)
            && (397..=427).contains(&y)
        {
            SetCapture(window);
        }
        if GetCapture() == window {
            let n = percent(x);
            if view(|v| v.level as i32) != n || msg != WM_MOUSEMOVE {
                update(window, LEVEL, &n.to_string());
            }
            if msg == WM_LBUTTONUP {
                ReleaseCapture();
            }
        }
    }
}

unsafe extern "system" fn window_proc(window: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_COMMAND => {
                let id = wp & 0xffff;
                let code = (wp >> 16) as u32;
                if code == 0 && (DEVICE..=PICK).contains(&id) && id != LEVEL {
                    PostMessageW(window, ACTION, id, 0);
                } else if id == LEVEL || (FIELD..=LOGO).contains(&id) {
                    edit_changed(window, id, code);
                }
                0
            }
            WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP => {
                slider(window, msg, lp);
                0
            }
            WM_DRAWITEM if lp != 0 => {
                view(|v| paint::button(&*(lp as *const _), v));
                1
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => view(|v| paint::edit_colors(wp as HDC, v)),
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                view(|v| paint::window(window, v));
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(window, msg, wp, lp),
        }
    }
}

fn create_window(dpi: i32) -> Result<HWND> {
    let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    let mut bounds = RECT {
        left: 0,
        top: 0,
        right: px(W, dpi),
        bottom: px(H, dpi),
    };
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            lpszClassName: CLASS,
            hIcon: draw::app_icon(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 || AdjustWindowRect(&mut bounds, style, 0) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let window = CreateWindowExW(
            0,
            CLASS,
            w!("M55 Control"),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        if window.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(window)
    }
}

fn open(monitor: bool) -> Result<()> {
    unsafe {
        // Detach only a private console allocated for an Explorer launch.
        let mut pid = 0;
        if GetConsoleProcessList(&mut pid, 1) == 1 {
            FreeConsole();
        }
        SetProcessDPIAware();
    }
    let dpi = unsafe { GetDpiForSystem() as i32 }.max(96);
    let theme = Theme::load();
    edit(|v| {
        v.dpi = dpi;
        v.theme = theme;
    });
    let window = create_window(dpi)?;
    theme.caption(window);
    let font = Font::new(14, false, dpi);
    let result = panel::run(window, &font, monitor);
    unsafe {
        if IsWindow(window) != 0 {
            DestroyWindow(window);
        }
    }
    result
}

pub(crate) fn run(monitor: bool) -> Result<()> {
    if let Err(error) = open(monitor) {
        unsafe {
            MessageBoxW(
                null_mut(),
                wide(&error.to_string()).as_ptr(),
                w!("M55 Control"),
                MB_OK | MB_ICONERROR,
            );
        }
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slider_rounds_and_clamps() {
        assert_eq!(percent(SLIDER_X - 20), 0);
        assert_eq!(percent(SLIDER_X + SLIDER_W / 2), 50);
        assert_eq!(percent(SLIDER_X + SLIDER_W + 5), 100);
    }
}
