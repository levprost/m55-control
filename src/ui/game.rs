//! Standalone hardware-mode panel for testing games.
use super::*;
use crate::device::{dpi::hardware_dpi, hardware_settings, select_side};

const DPI_800: u32 = WM_APP + 8;
const DPI_3000: u32 = WM_APP + 9;
const REFRESH: u32 = WM_APP + 10;

fn refresh(status: HWND) -> Option<u16> {
    match hardware_settings() {
        Ok((info, side)) => {
            let pair = match side {
                Side::Left => "Left",
                Side::Right => "Right",
            };
            let [x, y] = info.live;
            let dpi = if x == y {
                x.to_string()
            } else {
                format!("{x} x {y}")
            };
            let action = if info.saved.is_some() {
                "Buttons save DPI and color to this stage"
            } else {
                "Temporary DPI only, color unchanged"
            };
            update(
                status,
                &format!(
                    "Stage {}   |   {dpi} DPI   |   {pair} primary + {pair} side\r\n{action}",
                    info.stage
                ),
            );
            Some(info.stage)
        }
        Err(e) => {
            update(status, &e.to_string());
            None
        }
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
        ("Primary + side", 94, ("Left", 2), ("Right", 3)),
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
        [14, 140, 108, 28],
        WS_TABSTOP,
        10,
    )?;
    control(
        window,
        w!("STATIC"),
        "Changes both the main click and the active side buttons.",
        [140, 140, 230, 40],
        0,
        0,
    )?;
    let mut stage = refresh(status);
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
            DPI_800 | DPI_3000 => match stage {
                Some(id) if msg.message == DPI_800 => hardware_dpi(id, 800, [255, 0, 0]),
                Some(id) => hardware_dpi(id, 3000, [0, 255, 0]),
                None => Err("Refresh before changing DPI".into()),
            },
            LEFT_PAIR => select_side(Side::Left),
            RIGHT_PAIR => select_side(Side::Right),
            REFRESH => Ok(()),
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
            Ok(()) => stage = refresh(status),
            Err(e) => {
                stage = None;
                update(status, &e.to_string());
            }
        }
    }
}

pub(crate) fn run() -> Result<(), Box<dyn Error>> {
    let window = create_window(w!("M55 Control - Game test"), 400, 230, WS_EX_TOPMOST)?;
    let result = show(window);
    if unsafe { IsWindow(window) } != 0 {
        unsafe {
            DestroyWindow(window);
        }
    }
    result
}
