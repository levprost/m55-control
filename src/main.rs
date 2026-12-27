use hidapi::{HidApi, HidDevice};
use std::error::Error;
use std::time::{Duration, Instant};

const VID: u16 = 0x1b1c;
const PID: u16 = 0x1b70;
const REPORT_SIZE: usize = 64;

fn open_mouse() -> Result<HidDevice, Box<dyn Error>> {
    let api = HidApi::new()?;
    let mut devices = api.device_list().filter(|info| {
        info.vendor_id() == VID
            && info.product_id() == PID
            && info.usage_page() == 0xff42
            && info.usage() == 1
    });
    let mouse = devices.next().ok_or("M55 RGB PRO not found")?;
    if devices.next().is_some() {
        return Err("Multiple M55 devices found".into());
    }
    Ok(mouse.open_device(&api)?)
}

fn property(device: &HidDevice, id: u8) -> Result<u16, Box<dyn Error>> {
    // Windows HID writes include a report ID. Reads omit the zero ID.
    let mut request = [0; REPORT_SIZE + 1];
    request[1..4].copy_from_slice(&[8, 2, id]);
    if device.write(&request)? != request.len() {
        return Err("Short HID write".into());
    }
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut report = [0; REPORT_SIZE];
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        let length = device.read_timeout(&mut report, remaining.as_millis() as i32)?;
        if length == REPORT_SIZE && report.starts_with(&[0, 2]) {
            if report[2] != 0 {
                return Err(format!("Property {id:#x} rejected ({})", report[2]).into());
            }
            return Ok(u16::from_le_bytes([report[3], report[4]]));
        }
    }
    Err(format!("Timeout reading property {id:#x}").into())
}

fn button_state(report: &[u8]) -> Option<u8> {
    // Property replies also start with 00 02, but carry a value after the status byte.
    if report.len() == REPORT_SIZE
        && report.starts_with(&[0, 2])
        && report[3..].iter().all(|&byte| byte == 0)
    {
        return Some(report[2]);
    }
    None
}

fn watch(device: &HidDevice) -> Result<(), Box<dyn Error>> {
    let mut report = [0; REPORT_SIZE];
    let mut previous = 0;
    println!("Press the side buttons and DPI button. Ctrl+C to stop.");
    loop {
        let length = device.read(&mut report)?;
        let Some(buttons) = button_state(&report[..length]) else {
            continue;
        };
        for (mask, name) in [
            (8, "Left back"),
            (16, "Left forward"),
            (32, "Right back"),
            (64, "Right forward"),
            (128, "DPI"),
        ] {
            if (previous ^ buttons) & mask != 0 {
                println!("{name} {}", if buttons & mask != 0 { "down" } else { "up" });
            }
        }
        previous = buttons;
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("status") => {
            let mouse = open_mouse()?;
            if property(&mouse, 0x12)? != PID {
                return Err("Unexpected device response".into());
            }
            let mode = property(&mouse, 3)?;
            let x = property(&mouse, 0x21)?;
            let y = property(&mouse, 0x22)?;
            println!("M55 RGB PRO | mode {mode} | DPI {x} x {y}");
        }
        Some("watch") => watch(&open_mouse()?)?,
        _ => println!("Usage: m55-control <status|watch>"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
