//! Standalone hardware-mode panel for testing games.
use super::*;
use crate::device::{hardware_dpi, hardware_settings, select_side};

const DPI_800: u32 = WM_APP + 8;
const DPI_3000: u32 = WM_APP + 9;
const REFRESH: u32 = WM_APP + 10;

fn refresh(status: HWND) {
    let primary = match Primary::current() {
        Primary::Left => "Left",
        Primary::Right => "Right",
    };
    match hardware_settings() {
        Ok((dpi, side)) => {
            let pair = match side {
                Side::Left => "Left",
                Side::Right => "Right",
            };
            update(
                status,
                &format!("{dpi} DPI   |   {pair} side   |   {primary} primary"),
            );
        }
        Err(e) => update(status, &e.to_string()),
    }
}

fn show(window: HWND) -> Result<(), Box<dyn Error>> {
    let status = control(
        window,
        w!("STATIC"),
        "Reading M55...",
        [14, 14, 354, 36],
        0,
        0,
    )?;
    for (name, y, left, right) in [
        ("Sensitivity", 54, ("800 DPI", 8), ("3000 DPI", 9)),
        ("Side buttons", 94, ("Left side", 2), ("Right side", 3)),
        ("Primary (Windows)", 134, ("Left", 6), ("Right", 7)),
    ] {
        control(window, w!("STATIC"), name, [14, y + 6, 126, 24], 0, 0)?;
        for (x, (label, id)) in [(142, left), (258, right)] {
            control(window, w!("BUTTON"), label, [x, y, 108, 32], WS_TABSTOP, id)?;
        }
    }
    control(
        window,
        w!("BUTTON"),
        "Refresh",
        [14, 180, 108, 28],
        WS_TABSTOP,
        10,
    )?;
    control(
        window,
        w!("STATIC"),
        "Primary applies to all Windows mice.",
        [140, 186, 230, 34],
        0,
        0,
    )?;
    refresh(status);
    unsafe {
        ShowWindow(window, SW_SHOWNORMAL);
    }
    let mut msg = MSG::default();
    loop {
        let received = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if received == -1 {
            return Err(std::io::Error::last_os_error().into());
        }
        if received == 0 {
            return Ok(());
        }
        let result: Result<(), Box<dyn Error>> = match msg.message {
            DPI_800 => hardware_dpi(800),
            DPI_3000 => hardware_dpi(3000),
            LEFT_PAIR => select_side(Side::Left),
            RIGHT_PAIR => select_side(Side::Right),
            PRIMARY_LEFT => Primary::Left.set().map_err(Into::into),
            PRIMARY_RIGHT => Primary::Right.set().map_err(Into::into),
            REFRESH | WM_SETTINGCHANGE => Ok(()),
            _ => {
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if unsafe { IsWindow(window) } == 0 {
                    return Ok(());
                }
                continue;
            }
        };
        match result {
            Ok(()) => refresh(status),
            Err(e) => update(status, &e.to_string()),
        }
    }
}

pub(crate) fn run() -> Result<(), Box<dyn Error>> {
    let window = create_window(w!("M55 Control - Game test"), 400, 270, WS_EX_TOPMOST)?;
    let result = show(window);
    if unsafe { IsWindow(window) } != 0 {
        unsafe {
            DestroyWindow(window);
        }
    }
    result
}
