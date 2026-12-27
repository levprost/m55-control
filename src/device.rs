//! HID reports and commands specific to the Corsair M55 RGB PRO.
pub(crate) mod brightness;
pub(crate) mod dpi;
use crate::profile::Stage;
use hidapi::{HidApi, HidDevice};
use std::{
    error::Error,
    time::{Duration, Instant},
};

const VID: u16 = 0x1b1c;
pub(crate) const PID: u16 = 0x1b70;
pub(crate) const REPORT_SIZE: usize = 64;

pub(crate) fn open_mouse(usage: u16) -> Result<HidDevice, Box<dyn Error>> {
    let api = HidApi::new()?;
    let mut devices = api.device_list().filter(|info| {
        info.vendor_id() == VID
            && info.product_id() == PID
            && info.usage_page() == 0xff42
            && info.usage() == usage
    });
    let mouse = devices.next().ok_or("M55 RGB PRO not found")?;
    if devices.next().is_some() {
        return Err("Multiple M55 devices found".into());
    }
    Ok(mouse.open_device(&api)?)
}

pub(crate) fn command(device: &HidDevice, payload: &[u8]) -> Result<u16, Box<dyn Error>> {
    let [low, high, _] = command_value(device, payload)?;
    Ok(u16::from_le_bytes([low, high]))
}

fn command_value(device: &HidDevice, payload: &[u8]) -> Result<[u8; 3], Box<dyn Error>> {
    // Bragi replies identify the command but not the requested property.
    // Discard pending replies before sending another request on the control interface.
    let mut report = [0; REPORT_SIZE];
    for _ in 0..32 {
        if device.read_timeout(&mut report, 0)? == 0 {
            break;
        }
    }
    // Windows HID writes include a report ID. Reads omit the zero ID.
    let mut request = [0; REPORT_SIZE + 1];
    request[1] = 8;
    request[2..2 + payload.len()].copy_from_slice(payload);
    if device.write(&request)? != request.len() {
        return Err("Short HID write".into());
    }
    let deadline = Instant::now() + Duration::from_millis(500);
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        let length = device.read_timeout(&mut report, remaining.as_millis() as i32)?;
        if length == REPORT_SIZE && report.starts_with(&[0, payload[0]]) {
            if report[2] != 0 {
                return Err(format!("Command {:#x} rejected ({})", payload[0], report[2]).into());
            }
            return Ok([report[3], report[4], report[5]]);
        }
    }
    Err(format!("Timeout for command {:#x}", payload[0]).into())
}

pub(crate) fn property(device: &HidDevice, id: u8) -> Result<u16, Box<dyn Error>> {
    command(device, &[2, id])
}

pub(crate) fn set_property(device: &HidDevice, id: u8, value: u16) -> Result<(), Box<dyn Error>> {
    let [low, high] = value.to_le_bytes();
    command(device, &[1, id, 0, low, high])?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

const HANDEDNESS: u8 = 0x52;

impl Side {
    // The device flag means left-handed use, which activates the RIGHT pair.
    fn from_handedness(value: u16) -> Result<Self, Box<dyn Error>> {
        match value {
            0 => Ok(Self::Left),
            1 => Ok(Self::Right),
            _ => Err("Unexpected handedness value".into()),
        }
    }

    fn handedness(self) -> u16 {
        match self {
            Self::Left => 0,
            Self::Right => 1,
        }
    }
}

fn read_side(mouse: &HidDevice) -> Result<Side, Box<dyn Error>> {
    Side::from_handedness(property(mouse, HANDEDNESS)?)
}

fn hardware_mouse() -> Result<HidDevice, Box<dyn Error>> {
    let mouse = open_mouse(1)?;
    if property(&mouse, 0x12)? != PID || property(&mouse, 3)? != 1 {
        return Err("Close iCUE and M55 Control monitor first".into());
    }
    Ok(mouse)
}

pub(crate) fn select_side(side: Side) -> Result<(), Box<dyn Error>> {
    let mouse = hardware_mouse()?;
    if read_side(&mouse)? != side {
        set_property(&mouse, HANDEDNESS, side.handedness())?;
        if read_side(&mouse)? != side {
            return Err("Side selection was not confirmed".into());
        }
    }
    println!("{side:?} primary + {side:?} side");
    Ok(())
}

pub(crate) struct HardwareSettings {
    pub dpi: dpi::Snapshot,
    pub side: Side,
    pub brightness: Option<u16>,
}

pub(crate) fn hardware_settings() -> Result<HardwareSettings, Box<dyn Error>> {
    let mouse = hardware_mouse()?;
    Ok(HardwareSettings {
        side: read_side(&mouse)?,
        dpi: dpi::read(&mouse, property(&mouse, 0x1e)?)?,
        brightness: brightness::read(&mouse).ok(),
    })
}

pub(crate) fn lighting(indicator: [u8; 3], logo: [u8; 3]) -> [u8; 12] {
    let [r, g, b] = indicator;
    let [lr, lg, lb] = logo;
    [6, 0, 6, 0, 0, 0, r, lr, g, lg, b, lb]
}

pub(crate) fn apply_stage(
    device: &HidDevice,
    stage: &Stage,
    logo: [u8; 3],
) -> Result<(), Box<dyn Error>> {
    for axis in [0x21, 0x22] {
        set_property(device, axis, stage.dpi)?;
    }
    command(device, &lighting(stage.indicator, logo))?;
    if property(device, 0x21)? != stage.dpi || property(device, 0x22)? != stage.dpi {
        return Err("DPI readback mismatch".into());
    }
    println!("{} DPI", stage.dpi);
    Ok(())
}

pub(crate) fn button_state(report: &[u8]) -> Option<u8> {
    // The second HID interface carries button reports only.
    if report.len() == REPORT_SIZE
        && report.starts_with(&[0, 2])
        && report[3..].iter().all(|&byte| byte == 0)
    {
        return Some(report[2]);
    }
    None
}

pub(crate) fn status() -> Result<(), Box<dyn Error>> {
    let mouse = open_mouse(1)?;
    if property(&mouse, 0x12)? != PID {
        return Err("Unexpected device response".into());
    }
    let mode = property(&mouse, 3)?;
    let index = property(&mouse, 0x1e)?;
    let hardware = if mode == 1 && (1..=5).contains(&index) {
        Some(dpi::read(&mouse, index)?)
    } else {
        None
    };
    let [x, y] = match &hardware {
        Some(info) => info.live,
        None => [property(&mouse, 0x21)?, property(&mouse, 0x22)?],
    };
    println!("M55 RGB PRO | mode {mode} | stage {index} | DPI {x} x {y}");
    if mode == 1 {
        let side = read_side(&mouse)?;
        println!("{side:?} primary + {side:?} side");
        match brightness::read(&mouse) {
            Ok(value) => println!("Brightness: {value}%"),
            Err(error) => eprintln!("Brightness unavailable: {error}"),
        }
    }
    if let Some(info) = hardware {
        println!("Stage indicator: {}", crate::profile::hex(info.indicator));
        if let Some([sx, sy]) = info.saved {
            println!("Stage DPI: {sx} x {sy}");
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::color;

    #[test]
    fn maps_handedness_to_the_physical_primary_and_side_pair() {
        assert_eq!(Side::Left.handedness(), 0);
        assert_eq!(Side::Right.handedness(), 1);
        assert_eq!(Side::from_handedness(0).unwrap(), Side::Left);
        assert_eq!(Side::from_handedness(1).unwrap(), Side::Right);
        assert!(Side::from_handedness(2).is_err());
    }

    #[test]
    fn encodes_two_rgb_zones_by_channel() {
        assert_eq!(
            lighting(color("#123456").unwrap(), color("abcdef").unwrap()),
            [6, 0, 6, 0, 0, 0, 0x12, 0xab, 0x34, 0xcd, 0x56, 0xef]
        );
        assert!(color("12Г©56").is_err());
    }

    #[test]
    fn ignores_dpi_reply_and_short_reports() {
        let mut report = [0; REPORT_SIZE];
        report[..5].copy_from_slice(&[0, 2, 0, 184, 11]);
        assert_eq!(button_state(&report), None);
        assert_eq!(button_state(&report[..3]), None);
    }

    #[test]
    fn reads_simultaneous_buttons_and_release() {
        let mut report = [0; REPORT_SIZE];
        report[1] = 2;
        report[2] = 0x78;
        assert_eq!(button_state(&report), Some(0x78));
        report[2] = 0;
        assert_eq!(button_state(&report), Some(0));
    }
}
