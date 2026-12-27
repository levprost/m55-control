//! Native Windows controls and message handling.
pub(crate) mod game;
use crate::{
    device::Side,
    primary::Primary,
    profile::{Profile, hex},
    session::{BUTTON_NAMES, Event, Session},
};
use std::{error::Error, ptr::null_mut};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
    core::{PCWSTR, w},
};

const APPLY: u32 = WM_APP + 1;
const LEFT_PAIR: u32 = WM_APP + 2;
const RIGHT_PAIR: u32 = WM_APP + 3;
const RESUME: u32 = WM_APP + 4;
const TOGGLE_SIDES: u32 = WM_APP + 5;
const PRIMARY_LEFT: u32 = WM_APP + 6;
const PRIMARY_RIGHT: u32 = WM_APP + 7;
const CLASS: PCWSTR = w!("M55Control");

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn text(window: HWND) -> String {
    let mut data = [0; 32];
    let len = unsafe { GetWindowTextW(window, data.as_mut_ptr(), data.len() as i32) };
    String::from_utf16_lossy(&data[..len as usize])
}

fn update(window: HWND, value: &str) {
    unsafe {
        SetWindowTextW(window, wide(value).as_ptr());
    }
}

unsafe extern "system" fn window_proc(window: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_COMMAND && (1..=10).contains(&wp) {
            PostMessageW(window, WM_APP + wp as u32, 0, 0);
            return 0;
        }
        DefWindowProcW(window, msg, wp, lp)
    }
}

fn control(
    parent: HWND,
    class: PCWSTR,
    value: &str,
    position: [i32; 4],
    style: u32,
    id: usize,
) -> Result<HWND, Box<dyn Error>> {
    let [x, y, width, height] = position;
    let handle = unsafe {
        CreateWindowExW(
            0,
            class,
            wide(value).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            x,
            y,
            width,
            height,
            parent,
            id as HMENU,
            null_mut(),
            null_mut(),
        )
    };
    if handle.is_null() {
        return Err(std::io::Error::last_os_error().into());
    }
    unsafe {
        SendMessageW(
            handle,
            WM_SETFONT,
            GetStockObject(DEFAULT_GUI_FONT) as usize,
            1,
        );
    }
    Ok(handle)
}

struct Panel {
    counts: [u32; 8],
    buttons: [HWND; 8],
    fields: [(HWND, HWND); 5],
    logo: HWND,
    status: HWND,
    resume: HWND,
    side_toggle: HWND,
    sides: [HWND; 2],
    primary: [HWND; 2],
}

impl Panel {
    fn create(window: HWND, profile: &Profile) -> Result<Self, Box<dyn Error>> {
        let label = |value: &str, pos| control(window, w!("STATIC"), value, pos, 0, 0);
        let edit = |value: &str, pos| {
            control(
                window,
                w!("EDIT"),
                value,
                pos,
                WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                0,
            )
        };
        label("Button monitor", [18, 16, 230, 22])?;
        label("DPI stages", [286, 16, 230, 22])?;
        let mut buttons = [null_mut(); 8];
        for (i, name) in BUTTON_NAMES.iter().enumerate() {
            buttons[i] = label(&format!("{name}    0"), [18, 46 + i as i32 * 33, 240, 26])?;
        }
        label("DPI", [320, 45, 75, 20])?;
        label("Indicator", [412, 45, 100, 20])?;
        let mut fields = [(null_mut(), null_mut()); 5];
        for (i, item) in profile.stages.iter().enumerate() {
            let y = 70 + i as i32 * 36;
            label(&format!("{}", i + 1), [286, y + 3, 28, 21])?;
            fields[i] = (
                edit(&item.dpi.to_string(), [320, y, 76, 25])?,
                edit(&hex(item.indicator), [412, y, 100, 25])?,
            );
        }
        label("Logo color", [286, 258, 116, 22])?;
        let logo = edit(&hex(profile.logo), [412, 254, 100, 25])?;
        control(
            window,
            w!("BUTTON"),
            "Apply & save",
            [286, 294, 226, 32],
            WS_TABSTOP,
            1,
        )?;
        let side_toggle = control(
            window,
            w!("BUTTON"),
            "Enable side selection for games (changes handedness)",
            [18, 338, 494, 26],
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            5,
        )?;
        let left = control(
            window,
            w!("BUTTON"),
            "Left side",
            [18, 370, 152, 32],
            WS_TABSTOP,
            2,
        )?;
        let right = control(
            window,
            w!("BUTTON"),
            "Right side",
            [180, 370, 152, 32],
            WS_TABSTOP,
            3,
        )?;
        let resume = control(
            window,
            w!("BUTTON"),
            "Resume control",
            [342, 370, 170, 32],
            WS_TABSTOP,
            4,
        )?;
        unsafe {
            EnableWindow(resume, 0);
            SendMessageW(side_toggle, BM_SETCHECK, profile.side_selection as usize, 0);
            EnableWindow(left, profile.side_selection as i32);
            EnableWindow(right, profile.side_selection as i32);
        }
        label("Primary button (all Windows mice)", [18, 420, 494, 22])?;
        let primary_left = control(
            window,
            w!("BUTTON"),
            "Left",
            [18, 446, 152, 32],
            WS_TABSTOP,
            6,
        )?;
        let primary_right = control(
            window,
            w!("BUTTON"),
            "Right",
            [180, 446, 152, 32],
            WS_TABSTOP,
            7,
        )?;
        let status = label("Connecting...", [18, 494, 494, 55])?;
        Ok(Self {
            counts: [0; 8],
            buttons,
            fields,
            logo,
            status,
            resume,
            side_toggle,
            sides: [left, right],
            primary: [primary_left, primary_right],
        })
    }

    fn refresh_primary(&self) {
        let current = Primary::current();
        for (button, side) in self
            .primary
            .into_iter()
            .zip([Primary::Left, Primary::Right])
        {
            let active = current == side;
            let name = match side {
                Primary::Left => "Left",
                Primary::Right => "Right",
            };
            update(
                button,
                &format!("{name}{}", if active { " (primary)" } else { "" }),
            );
            unsafe {
                EnableWindow(button, (!active) as i32);
            }
        }
    }

    fn show_buttons(&mut self, changed: u8, pressed: u8) {
        for (i, &control) in self.buttons.iter().enumerate() {
            let mask = 1 << i;
            if changed & mask == 0 {
                continue;
            }
            let down = pressed & mask != 0;
            if down {
                self.counts[i] += 1;
            }
            update(
                control,
                &format!(
                    "{}    {} {}",
                    BUTTON_NAMES[i],
                    self.counts[i],
                    if down { "●" } else { "" }
                ),
            );
        }
    }

    fn side_selection(&self) -> bool {
        unsafe { SendMessageW(self.side_toggle, BM_GETCHECK, 0, 0) == 1 }
    }

    fn settings(&self) -> String {
        let mut value = text(self.logo);
        for (dpi, indicator) in self.fields {
            value.push_str(&format!("\n{}={}", text(dpi), text(indicator)));
        }
        if self.side_selection() {
            value.push_str("\nside_selection=on");
        }
        value
    }
}

fn create_window(
    title: PCWSTR,
    width: i32,
    height: i32,
    style: u32,
) -> Result<HWND, Box<dyn Error>> {
    let window = unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            lpszClassName: CLASS,
            hbrBackground: (COLOR_WINDOW + 1) as HBRUSH,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        CreateWindowExW(
            style,
            CLASS,
            title,
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width,
            height,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    if window.is_null() {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(window)
}

pub(crate) fn run() -> Result<(), Box<dyn Error>> {
    let profile = Profile::load()?;
    let window = create_window(w!("M55 Control"), 550, 600, 0)?;
    let result = Panel::create(window, &profile).and_then(|mut panel| {
        panel.refresh_primary();
        unsafe {
            ShowWindow(window, SW_SHOWNORMAL);
        }
        panel.run(window, profile)
    });
    if unsafe { IsWindow(window) } != 0 {
        unsafe {
            DestroyWindow(window);
        }
    }
    result
}

impl Panel {
    fn run(&mut self, window: HWND, mut profile: Profile) -> Result<(), Box<dyn Error>> {
        let mut session = Session::new();
        let mut msg = MSG::default();
        let mut hardware_mode = false;
        loop {
            while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if matches!(msg.message, PRIMARY_LEFT | PRIMARY_RIGHT) {
                    let primary = if msg.message == PRIMARY_LEFT {
                        Primary::Left
                    } else {
                        Primary::Right
                    };
                    if let Err(e) = primary.set() {
                        update(self.status, &e.to_string());
                    }
                    self.refresh_primary();
                } else if msg.message == WM_SETTINGCHANGE {
                    self.refresh_primary();
                } else if msg.message == TOGGLE_SIDES {
                    let enabled = self.side_selection();
                    for side in self.sides {
                        unsafe {
                            EnableWindow(side, enabled as i32);
                        }
                    }
                    if !enabled && hardware_mode {
                        hardware_mode = false;
                        session.resume();
                        unsafe {
                            EnableWindow(self.resume, 0);
                        }
                    }
                } else if matches!(msg.message, LEFT_PAIR | RIGHT_PAIR) && self.side_selection() {
                    hardware_mode = true;
                    self.show_buttons(0xff, 0);
                    unsafe {
                        EnableWindow(self.resume, 1);
                    }
                    let (side, label) = if msg.message == LEFT_PAIR {
                        (Side::Left, "Left")
                    } else {
                        (Side::Right, "Right")
                    };
                    match session.select_side(side) {
                        Ok(()) => update(
                            self.status,
                            &format!(
                                "{label} side active in hardware mode. Monitoring and custom DPI are paused. Resume control after playing."
                            ),
                        ),
                        Err(e) => update(self.status, &e.to_string()),
                    }
                } else if msg.message == RESUME {
                    hardware_mode = false;
                    session.resume();
                    unsafe {
                        EnableWindow(self.resume, 0);
                    }
                } else if msg.message == APPLY {
                    let settings = self.settings();
                    match Profile::save(&settings) {
                        Ok(next) => {
                            profile = next;
                            session.apply_profile();
                            if hardware_mode {
                                update(
                                    self.status,
                                    "Profile saved. Select Resume control to use it.",
                                );
                            }
                        }
                        Err(e) => update(self.status, &e.to_string()),
                    }
                } else {
                    unsafe {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            if unsafe { IsWindow(window) } == 0 {
                return Ok(());
            }
            if hardware_mode {
                unsafe {
                    WaitMessage();
                }
                continue;
            }
            match session.poll(&profile) {
                Event::Idle => {}
                Event::Stage { index, dpi } => update(
                    self.status,
                    &format!(
                        "Stage {} of 5   -   {dpi} DPI   -   Press DPI to switch",
                        index + 1
                    ),
                ),
                Event::Buttons { changed, pressed } => self.show_buttons(changed, pressed),
                Event::Disconnected(error) => {
                    self.show_buttons(0xff, 0);
                    update(self.status, &error);
                }
            }
        }
    }
}
