//! Standalone hardware-mode panel for testing games.
use super::*;
use crate::device::{brightness, dpi::hardware_dpi, hardware_settings, select_side};

const SET_BRIGHTNESS: u32 = WM_APP + 6;
const DPI_800: u32 = WM_APP + 8;
const DPI_3000: u32 = WM_APP + 9;
const REFRESH: u32 = WM_APP + 10;

fn refresh(status: HWND, level: HWND) -> Option<u16> {
    match hardware_settings() {
        Ok(settings) => {
            let info = settings.dpi;
            let pair = match settings.side {
                Side::Left => "Left",
                Side::Right => "Right",
            };
            match settings.brightness {
                Some(percent) => update(level, &percent.to_string()),
                None => update(level, ""),
            }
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
            update(level, "");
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
        w!("STATIC"),
        "Brightness (%)",
        [14, 140, 126, 24],
        0,
        0,
    )?;
    let level = control(
        window,
        w!("EDIT"),
        "",
        [142, 137, 108, 26],
        WS_TABSTOP | WS_BORDER | ES_NUMBER as u32 | ES_CENTER as u32,
        0,
    )?;
    control(
        window,
        w!("BUTTON"),
        "Set brightness",
        [258, 134, 108, 32],
        WS_TABSTOP,
        6,
    )?;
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
        "0 to 100% for both the logo and the DPI indicator.",
        [140, 180, 230, 40],
        0,
        0,
    )?;
    let mut stage = refresh(status, level);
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
            SET_BRIGHTNESS => brightness::set(&text(level)),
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
            Ok(()) => stage = refresh(status, level),
            Err(e) => {
                stage = None;
                update(status, &e.to_string());
            }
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
