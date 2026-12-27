//! HID reports and commands specific to the Corsair M55 RGB PRO.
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

#[derive(Clone, Copy)]
pub(crate) enum Side {
    Left,
    Right,
}

const HANDEDNESS: u8 = 0x52;

fn hardware_mouse() -> Result<HidDevice, Box<dyn Error>> {
    let mouse = open_mouse(1)?;
    if property(&mouse, 0x12)? != PID || property(&mouse, 3)? != 1 {
        return Err("Close iCUE and M55 Control monitor first".into());
    }
    Ok(mouse)
}

pub(crate) fn select_side(side: Side) -> Result<(), Box<dyn Error>> {
    let mouse = hardware_mouse()?;
    let value = match side {
        Side::Left => 0,
        Side::Right => 1,
    };
    let previous = property(&mouse, HANDEDNESS)?;
    if previous > 1 {
        return Err("Unexpected handedness value".into());
    }
    if value != previous {
        set_property(&mouse, HANDEDNESS, value)?;
        if property(&mouse, HANDEDNESS)? != value {
            return Err("Side selection was not confirmed".into());
        }
    }
    Ok(())
}

pub(crate) fn hardware_settings() -> Result<(u16, Side), Box<dyn Error>> {
    let mouse = hardware_mouse()?;
    let dpi = property(&mouse, 0x21)?;
    if property(&mouse, 0x22)? != dpi {
        return Err("X and Y DPI differ".into());
    }
    let side = match property(&mouse, HANDEDNESS)? {
        0 => Side::Left,
        1 => Side::Right,
        _ => return Err("Unexpected handedness value".into()),
    };
    Ok((dpi, side))
}

fn indicator_property(stage: u16) -> Option<u8> {
    // The hardware stage index is one-based. Each stage has its own color property.
    (1..=5).contains(&stage).then(|| 0x2f + stage as u8 - 1)
}

// Hardware stage colors use BGR. Software-mode lighting has a separate layout.
fn indicator_rgb([blue, green, red]: [u8; 3]) -> [u8; 3] {
    [red, green, blue]
}

fn indicator_request(id: u8, [red, green, blue]: [u8; 3]) -> [u8; 6] {
    [1, id, 0, blue, green, red]
}

fn read_indicator(mouse: &HidDevice, id: u8) -> Result<[u8; 3], Box<dyn Error>> {
    Ok(indicator_rgb(command_value(mouse, &[2, id])?))
}

fn set_indicator(mouse: &HidDevice, property_id: u8, rgb: [u8; 3]) -> Result<(), Box<dyn Error>> {
    command(mouse, &indicator_request(property_id, rgb))?;
    Ok(())
}

pub(crate) fn hardware_dpi(dpi: u16, indicator: [u8; 3]) -> Result<(), Box<dyn Error>> {
    let mouse = hardware_mouse()?;
    let stage = property(&mouse, 0x1e)?;
    let color_id = indicator_property(stage).ok_or("Unsupported hardware DPI stage")?;
    let original = [property(&mouse, 0x21)?, property(&mouse, 0x22)?];
    let original_color = read_indicator(&mouse, color_id)?;
    let result = (|| {
        for axis in [0x21, 0x22] {
            set_property(&mouse, axis, dpi)?;
        }
        if property(&mouse, 0x21)? != dpi || property(&mouse, 0x22)? != dpi {
            return Err("DPI readback mismatch".into());
        }
        if original_color != indicator {
            set_indicator(&mouse, color_id, indicator)?;
        }
        if read_indicator(&mouse, color_id)? != indicator {
            return Err("DPI color readback mismatch".into());
        }
        Ok(())
    })();
    if result.is_err() {
        set_property(&mouse, 0x21, original[0])?;
        set_property(&mouse, 0x22, original[1])?;
        set_indicator(&mouse, color_id, original_color)?;
    }
    result
}

fn lighting(indicator: [u8; 3], logo: [u8; 3]) -> [u8; 12] {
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
    let x = property(&mouse, 0x21)?;
    let y = property(&mouse, 0x22)?;
    println!("M55 RGB PRO | mode {mode} | stage {index} | DPI {x} x {y}");

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::color;

    #[test]
    fn maps_only_supported_hardware_stages_to_color_properties() {
        assert_eq!(indicator_property(1), Some(0x2f));
        assert_eq!(indicator_property(3), Some(0x31));
        assert_eq!(indicator_property(5), Some(0x33));
        assert_eq!(indicator_property(0), None);
        assert_eq!(indicator_property(6), None);
    }

    #[test]
    fn writes_hardware_indicator_presets_in_bgr_order() {
        assert_eq!(
            indicator_request(0x31, [255, 0, 0]),
            [1, 0x31, 0, 0, 0, 255]
        );
        assert_eq!(
            indicator_request(0x31, [0, 255, 0]),
            [1, 0x31, 0, 0, 255, 0]
        );
        assert_eq!(
            indicator_request(0x2f, [0, 0, 255]),
            [1, 0x2f, 0, 255, 0, 0]
        );
    }

    #[test]
    fn reads_hardware_indicator_as_rgb_and_preserves_rollback_bytes() {
        assert_eq!(indicator_rgb([0, 0, 255]), [255, 0, 0]);
        let original = [0x56, 0x34, 0x12];
        let rgb = indicator_rgb(original);
        assert_eq!(rgb, [0x12, 0x34, 0x56]);
        assert_eq!(indicator_request(0x31, rgb)[3..], original);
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
