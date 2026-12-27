use super::{PID, REPORT_SIZE, button_state, open_mouse, property, set_property};
use std::{
    error::Error,
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*},
    core::w,
};

const LABELS: [&str; 8] = [
    "Левая",
    "Правая",
    "Колёсико",
    "Слева · задняя",
    "Слева · передняя",
    "Справа · задняя",
    "Справа · передняя",
    "DPI",
];

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let device = open_mouse(1)?;
    if property(&device, 0x12)? != PID || property(&device, 3)? != 1 {
        return Err("Close iCUE before starting the monitor".into());
    }
    let input = open_mouse(2)?;
    // Built-in Win32 controls belong to this thread and are destroyed with the parent.
    unsafe {
        let window = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("STATIC"),
            w!("M55 Control — Монитор кнопок"),
            WS_CAPTION | WS_SYSMENU,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            510,
            355,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        if window.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let result = (|| -> Result<(), Box<dyn Error>> {
            let mut controls = [null_mut(); 8];
            for (i, label) in LABELS.iter().enumerate() {
                let text = wide(&format!("{label}   ·   0"));
                let control = CreateWindowExW(
                    0,
                    w!("BUTTON"),
                    text.as_ptr(),
                    WS_CHILD | WS_VISIBLE,
                    16 + (i as i32 % 2) * 238,
                    16 + (i as i32 / 2) * 62,
                    226,
                    52,
                    window,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                );
                if control.is_null() {
                    return Err(std::io::Error::last_os_error().into());
                }
                SendMessageW(
                    control,
                    WM_SETFONT,
                    GetStockObject(DEFAULT_GUI_FONT) as usize,
                    1,
                );
                controls[i] = control;
            }
            let hint = CreateWindowExW(
                0,
                w!("STATIC"),
                w!("Нажимайте кнопки мыши. Число показывает количество нажатий."),
                WS_CHILD | WS_VISIBLE,
                16,
                271,
                470,
                32,
                window,
                null_mut(),
                null_mut(),
                null_mut(),
            );
            SendMessageW(
                hint,
                WM_SETFONT,
                GetStockObject(DEFAULT_GUI_FONT) as usize,
                1,
            );
            ShowWindow(window, SW_SHOWNORMAL);
            let mut counts = [0u32; 8];
            let mut previous = 0;
            let mut report = [0; REPORT_SIZE];
            let mut msg = MSG::default();
            let deadline = Instant::now() + Duration::from_secs(120);
            let session = set_property(&device, 3, 2).and_then(|_| {
                while Instant::now() < deadline {
                    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    if IsWindow(window) == 0 {
                        break;
                    }
                    let length = input.read_timeout(&mut report, 40)?;
                    let Some(state) = button_state(&report[..length]) else {
                        continue;
                    };
                    for (i, &control) in controls.iter().enumerate() {
                        let mask = 1 << i;
                        if (state ^ previous) & mask == 0 {
                            continue;
                        }
                        let down = state & mask != 0;
                        if down {
                            counts[i] += 1;
                        }
                        let text = wide(&format!(
                            "{}   ·   {} {}",
                            LABELS[i],
                            counts[i],
                            if down { "●" } else { "" }
                        ));
                        SetWindowTextW(control, text.as_ptr());
                        SendMessageW(control, BM_SETSTATE, down as usize, 0);
                    }
                    previous = state;
                }
                Ok(())
            });
            set_property(&device, 3, 1)?;
            session
        })();
        if IsWindow(window) != 0 {
            DestroyWindow(window);
        }
        result
    }
}
