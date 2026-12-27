//! Control layout and transitions between hardware and software operation.
use super::*;
use crate::device::{brightness, dpi::hardware_dpi};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW, CommDlgExtendedError,
};
use windows_sys::Win32::UI::Controls::EM_SETLIMITTEXT;

struct Panel {
    window: HWND,
    profile: Profile,
    session: Option<Session>,
    swatches: [u32; 16],
}

fn controls(window: HWND, font: &Font, profile: &Profile) -> Result<()> {
    let dpi = view(|v| v.dpi);
    let add = |id: usize, label: &str, [x, y, w, h]: [i32; 4], input: bool| -> Result<()> {
        let numeric = id == LEVEL || (FIELD..LOGO).contains(&id) && id.is_multiple_of(2);
        let (class, style) = if input {
            (
                w!("EDIT"),
                ES_CENTER as u32 | if numeric { ES_NUMBER as u32 } else { 0 },
            )
        } else {
            (w!("BUTTON"), BS_OWNERDRAW as u32)
        };
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class,
                wide(label).as_ptr(),
                WS_CHILD | WS_TABSTOP | style,
                px(x, dpi),
                px(y, dpi),
                px(w, dpi),
                px(h, dpi),
                window,
                id as HMENU,
                null_mut(),
                null_mut(),
            )
        };
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        unsafe {
            SendMessageW(hwnd, WM_SETFONT, font.0 as usize, 0);
            if input {
                SendMessageW(hwnd, EM_SETLIMITTEXT, 16, 0);
            }
            if id <= LIGHT {
                ShowWindow(hwnd, SW_SHOW);
            }
        }
        Ok(())
    };
    for (id, label, bounds) in [
        (DEVICE, "Device", [259, 0, 94, 71]),
        (SOFTWARE, "Software", [359, 0, 105, 71]),
        (DARK, "Dark", [576, 19, 67, 33]),
        (LIGHT, "Light", [644, 19, 67, 33]),
        (LOW, "800 DPI", [294, 132, 205, 40]),
        (HIGH, "3000 DPI", [509, 132, 205, 40]),
        (LOCK, "Unlock", [644, 225, 70, 32]),
        (LEFT, "Left", [294, 267, 205, 40]),
        (RIGHT, "Right", [509, 267, 205, 40]),
        (LEVEL, "", [544, 403, 43, 20]),
        (SET, "Apply", [623, 395, 91, 35]),
        (REFRESH, "Refresh", [612, 463, 102, 34]),
    ] {
        add(id, label, bounds, id == LEVEL)?;
    }
    for (i, stage) in profile.stages.iter().enumerate() {
        let y = 158 + 39 * i as i32;
        add(
            FIELD + 2 * i,
            &stage.dpi.to_string(),
            [101, y, 87, 20],
            true,
        )?;
        add(
            FIELD + 2 * i + 1,
            &hex(stage.indicator),
            [241, y, 101, 20],
            true,
        )?;
    }
    add(PICK, "Pick", [112, 346, 81, 32], false)?;
    add(LOGO, &hex(profile.logo), [241, 353, 101, 20], true)?;
    add(APPLY, "Save profile", [26, 393, 175, 36], false)?;
    add(START, "Start", [213, 393, 135, 36], false)?;
    Ok(())
}

impl Panel {
    fn message(&self, text: impl Into<String>, error: bool) {
        edit(|v| {
            v.message = text.into();
            v.error = error;
        });
        repaint(self.window);
    }
    fn enable(&self, id: usize, enabled: bool) {
        unsafe {
            EnableWindow(child(self.window, id), i32::from(enabled));
        }
    }
    fn sides(&self) {
        let (unlock, ready) = view(|v| (v.unlocked, v.side.is_some()));
        update(self.window, LOCK, if unlock { "Lock" } else { "Unlock" });
        for id in [LEFT, RIGHT] {
            self.enable(id, ready && unlock);
        }
    }

    fn refresh(&self) -> Result<()> {
        let result = device::hardware_settings();
        let data = result.as_ref().ok();
        let level = data.and_then(|s| s.brightness);
        edit(|v| {
            v.stage = data.map(|s| s.dpi.stage);
            v.live = data.map(|s| s.dpi.live);
            v.side = data.map(|s| s.side);
            v.stored = data.is_some_and(|s| s.dpi.saved.is_some());
            v.indicator = data.map_or(v.theme.palette().dim, |s| rgb(s.dpi.indicator));
            v.level = level.unwrap_or(0);
        });
        update(
            self.window,
            LEVEL,
            &level.map(|n| n.to_string()).unwrap_or_default(),
        );
        for id in [LOW, HIGH] {
            self.enable(id, data.is_some());
        }
        for id in [LEVEL, SET] {
            self.enable(id, level.is_some());
        }
        self.sides();
        result?;
        if level.is_none() {
            return Err("Cannot read brightness. Refresh to retry.".into());
        }
        self.message(
            "Hardware mode   /   Refresh after pressing the DPI button.",
            false,
        );
        Ok(())
    }

    fn page(&mut self, software: bool) -> Result<()> {
        if !software {
            self.stop();
        }
        edit(|v| v.software = software);
        for id in (LOW..=PICK).chain(FIELD..=LOGO) {
            let visible = (id >= APPLY) == software;
            unsafe {
                ShowWindow(
                    child(self.window, id),
                    if visible { SW_SHOW } else { SW_HIDE },
                );
            }
        }
        if !software {
            self.refresh()?;
        } else if self.session.is_none() {
            self.message(
                "Start software mode to use the profile. Game side buttons may be unavailable.",
                false,
            );
        }
        repaint(self.window);
        Ok(())
    }

    fn stop(&mut self) {
        self.session = None;
        edit(|v| {
            v.running = false;
            v.monitor = None;
            v.pressed = 0;
        });
        update(self.window, START, "Start");
        update(self.window, APPLY, "Save profile");
    }

    fn settings(&self) -> String {
        let read = |id| text(child(self.window, id));
        let mut data = read(LOGO);
        for i in 0..5 {
            let id = FIELD + i * 2;
            data.push_str(&format!("\n{}={}", read(id), read(id + 1)));
        }
        if self.profile.side_selection {
            data.push_str("\nside_selection=on");
        }
        data
    }

    fn start(&mut self) -> Result<()> {
        self.profile = Profile::parse(&self.settings())?;
        self.session = Some(Session::new());
        update(self.window, START, "Stop");
        update(self.window, APPLY, "Apply & save");
        edit(|v| {
            v.running = true;
            v.counts = [0; 8];
        });
        self.message("Connecting in software mode…", false);
        Ok(())
    }

    fn pick_logo(&mut self) -> Result<()> {
        let current = color(&text(child(self.window, LOGO))).unwrap_or(self.profile.logo);
        let mut picker = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: self.window,
            rgbResult: draw::bgr(rgb(current)),
            lpCustColors: self.swatches.as_mut_ptr(),
            Flags: CC_FULLOPEN | CC_RGBINIT,
            ..Default::default()
        };
        if unsafe { ChooseColorW(&mut picker) } == 0 {
            if unsafe { CommDlgExtendedError() } != 0 {
                return Err("Cannot open the color picker. Enter a hex color instead.".into());
            }
            return Ok(());
        }
        let [r, g, b, _] = picker.rgbResult.to_le_bytes();
        update(self.window, LOGO, &hex([r, g, b]));
        if let Some(session) = &mut self.session {
            self.profile.logo = [r, g, b];
            session.preview_logo(&self.profile)?;
            self.message(
                "Previewing logo color. Apply & save keeps this profile on this PC.",
                false,
            );
        } else {
            self.message(
                "Select Start to preview this color or Save profile to keep it on this PC.",
                false,
            );
        }
        Ok(())
    }

    fn action(&mut self, id: usize) -> Result<()> {
        match id {
            PICK => self.pick_logo()?,
            DARK | LIGHT => {
                let theme = if id == LIGHT {
                    Theme::Light
                } else {
                    Theme::Dark
                };
                if view(|v| v.theme) == theme {
                    return Ok(());
                }
                edit(|v| v.theme = theme);
                theme.caption(self.window);
                repaint(self.window);
                theme.save()?;
            }
            DEVICE | SOFTWARE => self.page(id == SOFTWARE)?,
            START if self.session.is_some() => {
                self.stop();
                self.message(
                    "Monitoring stopped. The mouse has returned to hardware mode.",
                    false,
                );
            }
            START => self.start()?,
            APPLY => {
                self.profile = Profile::save(&self.settings())?;
                if let Some(session) = &mut self.session {
                    session.apply_profile();
                } else {
                    self.message("Profile saved on this PC. Select Start to use it.", false);
                }
            }
            LOCK => {
                let next = Profile::allow_side_changes(!self.profile.side_selection)?;
                self.profile.side_selection = next.side_selection;
                edit(|v| v.unlocked = next.side_selection);
                self.sides();
                repaint(self.window);
            }
            REFRESH => self.refresh()?,
            LOW | HIGH | LEFT | RIGHT | SET => {
                let info = match id {
                    SET => {
                        brightness::set(&text(child(self.window, LEVEL)))?;
                        "Brightness updated on the mouse."
                    }
                    LEFT | RIGHT if self.profile.side_selection => {
                        device::select_side(if id == LEFT { Side::Left } else { Side::Right })?;
                        "Primary click and side buttons updated."
                    }
                    LOW | HIGH => {
                        let (stage, stored) = view(|v| (v.stage, v.stored));
                        let stage = stage.ok_or("Refresh before changing DPI.")?;
                        let (dpi, indicator) = if id == LOW {
                            (800, [255, 0, 0])
                        } else {
                            (3000, [0, 255, 0])
                        };
                        hardware_dpi(stage, dpi, indicator)?;
                        if stored {
                            "DPI and color saved to this stage."
                        } else {
                            "Temporary DPI applied."
                        }
                    }
                    _ => return Ok(()),
                };
                self.refresh()?;
                self.message(info, false);
            }
            _ => {}
        }
        Ok(())
    }

    fn poll(&mut self) {
        let Some(session) = &mut self.session else {
            return;
        };
        match session.poll(&self.profile) {
            Event::Idle => {}
            Event::Stage { index, dpi } => {
                edit(|v| v.monitor = Some(index));
                self.message(
                    format!("Software mode   /   Stage {}   /   {dpi} DPI", index + 1),
                    false,
                );
            }
            Event::Buttons { changed, pressed } if changed != 0 => {
                edit(|v| {
                    v.pressed = pressed;
                    for (i, count) in v.counts.iter_mut().enumerate() {
                        if changed & pressed & (1 << i) != 0 {
                            *count = count.saturating_add(1);
                        }
                    }
                });
                unsafe {
                    InvalidateRect(self.window, null_mut(), 0);
                }
            }
            Event::Buttons { .. } => {}
            Event::Disconnected(error) => {
                edit(|v| {
                    v.monitor = None;
                    v.pressed = 0;
                });
                self.message(error, true);
            }
        }
    }

    fn dispatch(&mut self) -> Result<()> {
        let mut msg = MSG::default();
        loop {
            let has_event = unsafe {
                if self.session.is_some() {
                    PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0
                } else {
                    match GetMessageW(&mut msg, null_mut(), 0, 0) {
                        -1 => return Err(std::io::Error::last_os_error().into()),
                        0 => return Ok(()),
                        _ => true,
                    }
                }
            };
            if !has_event {
                self.poll();
                continue;
            }
            if msg.message == WM_QUIT {
                return Ok(());
            }
            if msg.message == WM_LBUTTONDOWN {
                edit(|v| v.keyboard = false);
            } else if msg.message == WM_KEYDOWN && msg.wParam == 9 {
                edit(|v| v.keyboard = true);
            }
            if msg.message == ACTION {
                if let Err(e) = self.action(msg.wParam) {
                    self.message(e.to_string(), true);
                }
            } else {
                unsafe {
                    if IsDialogMessageW(self.window, &msg) == 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
        }
    }
}

pub(super) fn run(window: HWND, font: &Font, monitor: bool) -> Result<()> {
    let profile = Profile::load()?;
    controls(window, font, &profile)?;
    edit(|v| {
        v.unlocked = profile.side_selection;
        for (i, s) in profile.stages.iter().enumerate() {
            v.colors[i] = Some(rgb(s.indicator));
        }
        v.colors[5] = Some(rgb(profile.logo));
    });
    let mut panel = Panel {
        window,
        profile,
        session: None,
        swatches: [0xffffff; 16],
    };
    if let Err(e) = panel.page(monitor) {
        panel.message(e.to_string(), true);
    }
    if monitor {
        panel.start()?;
    }
    unsafe {
        ShowWindow(window, SW_SHOWNORMAL);
    }
    panel.dispatch()
}
