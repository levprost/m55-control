//! Mouse connection lifecycle, button events and timed previews.
use crate::device::{
    PID, REPORT_SIZE, apply_stage, button_state, command, open_mouse, property, set_property,
};
use crate::profile::{Profile, Stage};
use hidapi::HidDevice;
use std::{
    error::Error,
    time::{Duration, Instant},
};

pub(crate) fn preview(stages: &[Stage], logo: [u8; 3]) -> Result<(), Box<dyn Error>> {
    let device = &open_mouse(1)?;
    if property(device, 0x12)? != PID || property(device, 3)? != 1 {
        return Err("Close iCUE and switch the mouse to hardware mode first".into());
    }
    let initial_dpi = (property(device, 0x21)?, property(device, 0x22)?);
    let mut lighting_open = false;
    let result = (|| -> Result<(), Box<dyn Error>> {
        set_property(device, 3, 2)?;
        command(device, &[13, 0, 1])?;
        lighting_open = true;
        apply_stage(device, &stages[0], logo)?;
        if stages.len() == 1 {
            std::thread::sleep(Duration::from_secs(10));
        } else {
            println!("Press DPI to cycle. Hardware mode will resume in 30 seconds.");
            let mut index = 0;
            watch(
                &open_mouse(2)?,
                Some(Instant::now() + Duration::from_secs(30)),
                || {
                    index = (index + 1) % stages.len();
                    apply_stage(device, &stages[index], logo)
                },
            )?;
        }
        Ok(())
    })();
    let close = if lighting_open {
        command(device, &[5, 1, 0])
    } else {
        Ok(0)
    };
    set_property(device, 3, 1)?;
    close?;
    result?;
    let current_dpi = (property(device, 0x21)?, property(device, 0x22)?);
    println!("Hardware mode | DPI {} x {}", current_dpi.0, current_dpi.1);
    if current_dpi != initial_dpi {
        eprintln!(
            "Previous hardware DPI was {} x {}",
            initial_dpi.0, initial_dpi.1
        );
    }
    Ok(())
}

pub(crate) fn watch(
    device: &HidDevice,
    deadline: Option<Instant>,
    mut on_dpi: impl FnMut() -> Result<(), Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    let mut report = [0; REPORT_SIZE];
    let mut previous = 0;

    loop {
        let timeout = match deadline {
            None => -1,
            Some(end) => {
                let Some(left) = end.checked_duration_since(Instant::now()) else {
                    return Ok(());
                };
                left.as_millis() as i32
            }
        };
        let length = device.read_timeout(&mut report, timeout)?;
        if length == 0 {
            return Ok(());
        }
        let Some(buttons) = button_state(&report[..length]) else {
            continue;
        };
        for (index, name) in BUTTON_NAMES.iter().enumerate() {
            let mask = 1 << index;
            if (previous ^ buttons) & mask != 0 {
                println!("{name} {}", if buttons & mask != 0 { "down" } else { "up" });
            }
        }
        if buttons & !previous & DPI_BUTTON != 0 {
            on_dpi()?;
        }
        previous = buttons;
    }
}

pub(crate) const BUTTON_NAMES: [&str; 8] = [
    "Left click",
    "Right click",
    "Wheel click",
    "Left back",
    "Left forward",
    "Right back",
    "Right forward",
    "DPI",
];
const DPI_BUTTON: u8 = 0x80;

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
        command(&connection.device, &[13, 0, 1])?;
        connection.lighting_open = true;
        Ok(connection)
    }

    fn read_buttons(&mut self) -> Result<Option<u8>, Box<dyn Error>> {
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
            let _ = command(&self.device, &[5, 1, 0]);
        }
        let _ = set_property(&self.device, 3, 1);
    }
}

pub(crate) enum Event {
    Idle,
    Stage { index: usize, dpi: u16 },
    Buttons { changed: u8, pressed: u8 },
    Disconnected(String),
}

pub(crate) struct Session {
    connection: Option<Connection>,
    selected: Option<usize>,
    previous: u8,
    pending_stage: bool,
    retry_at: Instant,
}

impl Session {
    pub(crate) fn new() -> Self {
        Self {
            connection: None,
            selected: None,
            previous: 0,
            pending_stage: true,
            retry_at: Instant::now(),
        }
    }

    pub(crate) fn apply_profile(&mut self) {
        self.pending_stage = true;
    }

    pub(crate) fn preview_logo(&self, profile: &Profile) -> Result<(), Box<dyn Error>> {
        let mouse = self
            .connection
            .as_ref()
            .ok_or("Wait for the mouse to connect.")?;
        let index = self.selected.ok_or("Wait for the active DPI stage.")?;
        let packet = crate::device::lighting(profile.stages[index].indicator, profile.logo);
        command(&mouse.device, &packet)?;
        Ok(())
    }

    fn connect(&mut self, profile: &Profile) -> Result<(), Box<dyn Error>> {
        let mouse = Connection::open()?;
        if self.selected.is_none() {
            let current = property(&mouse.device, 0x21).ok();
            self.selected = Some(
                profile
                    .stages
                    .iter()
                    .position(|stage| Some(stage.dpi) == current)
                    .unwrap_or(0),
            );
        }
        self.connection = Some(mouse);
        self.pending_stage = true;
        Ok(())
    }

    pub(crate) fn poll(&mut self, profile: &Profile) -> Event {
        if self.connection.is_none() {
            if Instant::now() < self.retry_at {
                std::thread::sleep(Duration::from_millis(50));
                return Event::Idle;
            }
            if let Err(e) = self.connect(profile) {
                self.retry_at = Instant::now() + Duration::from_secs(2);
                return Event::Disconnected(format!("{e} - Retrying..."));
            }
        }
        let index = self.selected.unwrap_or(0);
        let Some(mouse) = self.connection.as_mut() else {
            return Event::Idle;
        };
        if self.pending_stage {
            if let Err(e) = apply_stage(&mouse.device, &profile.stages[index], profile.logo) {
                return self.disconnect(e);
            }
            self.pending_stage = false;
            return Event::Stage {
                index,
                dpi: profile.stages[index].dpi,
            };
        }
        match mouse.read_buttons() {
            Ok(Some(pressed)) => {
                let changed = self.previous ^ pressed;
                self.previous = pressed;
                if changed & pressed & DPI_BUTTON != 0 {
                    self.selected = Some((index + 1) % profile.stages.len());
                    self.pending_stage = true;
                }
                Event::Buttons { changed, pressed }
            }
            Ok(None) => Event::Idle,
            Err(e) => self.disconnect(e),
        }
    }

    fn disconnect(&mut self, error: Box<dyn Error>) -> Event {
        self.connection = None;
        self.previous = 0;
        self.retry_at = Instant::now() + Duration::from_secs(1);
        Event::Disconnected(format!("{error} - Reconnecting..."))
    }
}
