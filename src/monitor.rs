use super::{
    PID, REPORT_SIZE, Stage, apply_stage, button_state, color, open_mouse, property, set_property,
    stage,
};
use std::{
    error::Error,
    path::PathBuf,
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
    core::{PCWSTR, w},
};

const LABELS: [&str; 8] = [
    "Left click",
    "Right click",
    "Wheel click",
    "Left back",
    "Left forward",
    "Right back",
    "Right forward",
    "DPI",
];
const DEFAULTS: [&str; 5] = [
    "800=FF0000",
    "1500=FFFFFF",
    "3000=00FF00",
    "6000=800080",
    "9000=FFBF00",
];
const APPLY: u32 = WM_APP + 1;
const LEFT_PAIR: u32 = WM_APP + 2;
const RIGHT_PAIR: u32 = WM_APP + 3;
const RESUME: u32 = WM_APP + 4;
const TOGGLE_SIDES: u32 = WM_APP + 5;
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
        if msg == WM_COMMAND && (1..=5).contains(&wp) {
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

struct Profile {
    stages: [Stage; 5],
    logo: [u8; 3],
    side_selection: bool,
}

impl Profile {
    fn parse(value: &str) -> Result<Self, Box<dyn Error>> {
        let mut lines = value.lines();
        let logo = color(lines.next().ok_or("Missing logo color")?)?;
        let mut stages = Vec::new();
        let mut side_selection = false;
        for line in lines {
            if line == "side_selection=on" {
                side_selection = true;
                continue;
            }
            let (dpi, indicator) = line.split_once('=').ok_or("Expected DPI=RRGGBB")?;
            stages.push(stage(dpi, indicator)?);
        }
        Ok(Self {
            stages: stages.try_into().map_err(|_| "Expected five DPI stages")?,
            logo,
            side_selection,
        })
    }
}

fn profile_path() -> Result<PathBuf, Box<dyn Error>> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing LOCALAPPDATA")?)
            .join("M55 Control")
            .join("profile.txt"),
    )
}

struct Panel {
    buttons: [HWND; 8],
    fields: [(HWND, HWND); 5],
    logo: HWND,
    status: HWND,
    resume: HWND,
    side_toggle: HWND,
    sides: [HWND; 2],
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
        for (i, name) in LABELS.iter().enumerate() {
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
        let status = label("Connecting...", [18, 416, 494, 55])?;
        Ok(Self {
            buttons,
            fields,
            logo,
            status,
            resume,
            side_toggle,
            sides: [left, right],
        })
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

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

struct Connection {
    device: hidapi::HidDevice,
    input: hidapi::HidDevice,
    next_check: Instant,
    lighting_open: bool,
}

impl Connection {
    fn open() -> Result<Self, Box<dyn Error>> {
        let device = open_mouse(1)?;
        if property(&device, 0x12)? != PID || property(&device, 3)? != 1 {
            return Err("Close iCUE or another M55 Control window".into());
        }
        let input = open_mouse(2)?;
        let mut connection = Self {
            device,
            input,
            next_check: Instant::now() + Duration::from_secs(45),
            lighting_open: false,
        };
        set_property(&connection.device, 3, 2)?;
        super::command(&connection.device, &[13, 0, 1])?;
        connection.lighting_open = true;
        Ok(connection)
    }

    fn poll(
        &mut self,
        profile: &Profile,
        index: usize,
        changed: bool,
    ) -> Result<Option<u8>, Box<dyn Error>> {
        if changed {
            apply_stage(&self.device, &profile.stages[index], profile.logo)?;
        }
        if Instant::now() >= self.next_check {
            if property(&self.device, 3)? != 2 {
                return Err("Mouse left software mode".into());
            }
            self.next_check = Instant::now() + Duration::from_secs(45);
        }
        let mut report = [0; REPORT_SIZE];
        let length = self.input.read_timeout(&mut report, 50)?;
        Ok(button_state(&report[..length]))
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if self.lighting_open {
            let _ = super::command(&self.device, &[5, 1, 0]);
        }
        let _ = set_property(&self.device, 3, 1);
    }
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let path = profile_path()?;
    let mut profile = match std::fs::read_to_string(&path) {
        Ok(value) => Profile::parse(&value)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Profile::parse(&format!("00FFFF\n{}", DEFAULTS.join("\n")))?
        }
        Err(e) => return Err(e.into()),
    };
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
            0,
            CLASS,
            w!("M55 Control"),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            550,
            520,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    if window.is_null() {
        return Err(std::io::Error::last_os_error().into());
    }
    let result = (|| -> Result<(), Box<dyn Error>> {
        let panel = Panel::create(window, &profile)?;
        unsafe {
            ShowWindow(window, SW_SHOWNORMAL);
        }
        let mut counts = [0u32; 8];
        let mut previous = 0;
        let mut msg = MSG::default();
        let mut changed = true;
        let mut connection = None;
        let mut hardware_mode = false;
        let mut selected = None;
        let mut retry_at = Instant::now();
        loop {
            while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if msg.message == TOGGLE_SIDES {
                    let enabled = panel.side_selection();
                    for side in panel.sides {
                        unsafe {
                            EnableWindow(side, enabled as i32);
                        }
                    }
                    if !enabled && hardware_mode {
                        hardware_mode = false;
                        retry_at = Instant::now();
                        unsafe {
                            EnableWindow(panel.resume, 0);
                        }
                    }
                } else if matches!(msg.message, LEFT_PAIR | RIGHT_PAIR) && panel.side_selection() {
                    connection = None;
                    hardware_mode = true;
                    previous = 0;
                    for (i, &control) in panel.buttons.iter().enumerate() {
                        update(control, &format!("{}    {}", LABELS[i], counts[i]));
                    }
                    unsafe {
                        EnableWindow(panel.resume, 1);
                    }
                    let (side, label) = if msg.message == LEFT_PAIR {
                        (super::Side::Left, "Left")
                    } else {
                        (super::Side::Right, "Right")
                    };
                    match super::select_side(side) {
                        Ok(()) => update(
                            panel.status,
                            &format!(
                                "{label} side active in hardware mode. Monitoring and custom DPI are paused. Resume control after playing."
                            ),
                        ),
                        Err(e) => update(panel.status, &e.to_string()),
                    }
                } else if msg.message == RESUME {
                    hardware_mode = false;
                    retry_at = Instant::now();
                    unsafe {
                        EnableWindow(panel.resume, 0);
                    }
                } else if msg.message == APPLY {
                    let settings = panel.settings();
                    match Profile::parse(&settings) {
                        Ok(next) => {
                            std::fs::create_dir_all(path.parent().unwrap())?;
                            std::fs::write(&path, settings)?;
                            profile = next;
                            changed = true;
                            if hardware_mode {
                                update(
                                    panel.status,
                                    "Profile saved. Select Resume control to use it.",
                                );
                            }
                        }
                        Err(e) => update(panel.status, &e.to_string()),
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
            if connection.is_none() {
                if Instant::now() < retry_at {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                }
                match Connection::open() {
                    Ok(mouse) => {
                        if selected.is_none() {
                            let current = property(&mouse.device, 0x21).ok();
                            selected = Some(
                                profile
                                    .stages
                                    .iter()
                                    .position(|s| Some(s.dpi) == current)
                                    .unwrap_or(0),
                            );
                        }
                        connection = Some(mouse);
                        changed = true;
                    }
                    Err(e) => {
                        update(panel.status, &format!("{} - Retrying...", e));
                        retry_at = Instant::now() + Duration::from_secs(2);
                        continue;
                    }
                }
            }
            let index = selected.unwrap_or(0);
            let state = match connection.as_mut().unwrap().poll(&profile, index, changed) {
                Ok(state) => state,
                Err(e) => {
                    connection = None;
                    previous = 0;
                    for (i, &control) in panel.buttons.iter().enumerate() {
                        update(control, &format!("{}    {}", LABELS[i], counts[i]));
                    }
                    update(panel.status, &format!("{} - Reconnecting...", e));
                    retry_at = Instant::now() + Duration::from_secs(1);
                    continue;
                }
            };
            if changed {
                update(
                    panel.status,
                    &format!(
                        "Stage {} of 5   -   {} DPI   -   Press DPI to switch",
                        index + 1,
                        profile.stages[index].dpi
                    ),
                );
                changed = false;
            }
            let Some(state) = state else { continue };
            for (i, &control) in panel.buttons.iter().enumerate() {
                let mask = 1 << i;
                if (state ^ previous) & mask == 0 {
                    continue;
                }
                let down = state & mask != 0;
                if down {
                    counts[i] += 1;
                }
                update(
                    control,
                    &format!(
                        "{}    {} {}",
                        LABELS[i],
                        counts[i],
                        if down { "●" } else { "" }
                    ),
                );
            }
            if state & !previous & 0x80 != 0 {
                selected = Some((index + 1) % profile.stages.len());
                changed = true;
            }
            previous = state;
        }
    })();
    if unsafe { IsWindow(window) } != 0 {
        unsafe {
            DestroyWindow(window);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_requires_five_valid_stages_and_logo_color() {
        let value = format!("#00FFFF\n{}", DEFAULTS.join("\n"));
        let profile = Profile::parse(&value).unwrap();
        assert!(!profile.side_selection);
        assert!(
            Profile::parse(&format!("{value}\nside_selection=on"))
                .unwrap()
                .side_selection
        );
        assert_eq!(profile.logo, [0, 255, 255]);
        assert_eq!(profile.stages[2].dpi, 3000);
        assert_eq!(profile.stages[2].indicator, [0, 255, 0]);
        assert!(Profile::parse(&value.replace("3000", "99999")).is_err());
        assert!(Profile::parse(&value.replace("00FFFF", "invalid")).is_err());
        assert!(Profile::parse(&value.replace("\n9000=FFBF00", "")).is_err());
    }
}
