mod monitor;
use hidapi::{HidApi, HidDevice};
use std::error::Error;
use std::time::{Duration, Instant};

const VID: u16 = 0x1b1c;
const PID: u16 = 0x1b70;
const REPORT_SIZE: usize = 64;

fn open_mouse(usage: u16) -> Result<HidDevice, Box<dyn Error>> {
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

fn command(device: &HidDevice, payload: &[u8]) -> Result<u16, Box<dyn Error>> {
    // Windows HID writes include a report ID. Reads omit the zero ID.
    let mut request = [0; REPORT_SIZE + 1];
    request[1] = 8;
    request[2..2 + payload.len()].copy_from_slice(payload);
    if device.write(&request)? != request.len() {
        return Err("Short HID write".into());
    }
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut report = [0; REPORT_SIZE];
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        let length = device.read_timeout(&mut report, remaining.as_millis() as i32)?;
        if length == REPORT_SIZE && report.starts_with(&[0, payload[0]]) {
            if report[2] != 0 {
                return Err(format!("Command {:#x} rejected ({})", payload[0], report[2]).into());
            }
            return Ok(u16::from_le_bytes([report[3], report[4]]));
        }
    }
    Err(format!("Timeout for command {:#x}", payload[0]).into())
}

fn property(device: &HidDevice, id: u8) -> Result<u16, Box<dyn Error>> {
    command(device, &[2, id])
}

fn set_property(device: &HidDevice, id: u8, value: u16) -> Result<(), Box<dyn Error>> {
    let [low, high] = value.to_le_bytes();
    command(device, &[1, id, 0, low, high])?;
    Ok(())
}

#[derive(Clone, Copy)]
enum Side {
    Left,
    Right,
}

fn select_side(side: Side) -> Result<(), Box<dyn Error>> {
    let mouse = open_mouse(1)?;
    if property(&mouse, 0x12)? != PID || property(&mouse, 3)? != 1 {
        return Err("Switch to hardware mode first".into());
    }
    // M55 hardware handedness selects the active side pair.
    const HANDEDNESS: u8 = 0x52;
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

fn color(hex: &str) -> Result<[u8; 3], Box<dyn Error>> {
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Expected a six-digit RGB color".into());
    }
    let value = u32::from_str_radix(hex, 16)?.to_be_bytes();
    Ok([value[1], value[2], value[3]])
}

fn lighting(indicator: [u8; 3], logo: [u8; 3]) -> [u8; 12] {
    let [r, g, b] = indicator;
    let [lr, lg, lb] = logo;
    [6, 0, 6, 0, 0, 0, r, lr, g, lg, b, lb]
}

struct Stage {
    dpi: u16,
    indicator: [u8; 3],
}

fn apply_stage(device: &HidDevice, stage: &Stage, logo: [u8; 3]) -> Result<(), Box<dyn Error>> {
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

fn preview(device: &HidDevice, stages: &[Stage], logo: [u8; 3]) -> Result<(), Box<dyn Error>> {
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

fn button_state(report: &[u8]) -> Option<u8> {
    // The second HID interface carries button reports only.
    if report.len() == REPORT_SIZE
        && report.starts_with(&[0, 2])
        && report[3..].iter().all(|&byte| byte == 0)
    {
        return Some(report[2]);
    }
    None
}

fn watch(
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
        for (mask, name) in [
            (1, "Left click"),
            (2, "Right click"),
            (4, "Wheel click"),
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
        if buttons & !previous & 0x80 != 0 {
            on_dpi()?;
        }
        previous = buttons;
    }
}

fn stage(dpi: &str, indicator: &str) -> Result<Stage, Box<dyn Error>> {
    let dpi = dpi.parse::<u16>()?;
    if !(200..=12400).contains(&dpi) {
        return Err("DPI must be between 200 and 12400".into());
    }
    Ok(Stage {
        dpi,
        indicator: color(indicator)?,
    })
}

fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("status") => {
            let mouse = open_mouse(1)?;
            if property(&mouse, 0x12)? != PID {
                return Err("Unexpected device response".into());
            }
            let mode = property(&mouse, 3)?;
            let index = property(&mouse, 0x1e)?;
            let x = property(&mouse, 0x21)?;
            let y = property(&mouse, 0x22)?;
            println!("M55 RGB PRO | mode {mode} | stage {index} | DPI {x} x {y}");
        }
        Some("side") => {
            let side = match std::env::args().nth(2).as_deref() {
                Some("left") => Side::Left,
                Some("right") => Side::Right,
                _ => return Err("Usage: m55-control side <left|right>".into()),
            };
            select_side(side)?;
        }
        Some("monitor") => monitor::run()?,
        Some("watch") => watch(&open_mouse(2)?, None, || Ok(()))?,
        Some("cycle") => {
            let mut args = std::env::args().skip(2);
            let logo = color(&args.next().ok_or("Expected logo color")?)?;
            let mut stages = Vec::new();
            for pair in args {
                let (dpi, indicator) = pair.split_once('=').ok_or("Expected DPI=RRGGBB")?;
                stages.push(stage(dpi, indicator)?);
            }
            if !(2..=5).contains(&stages.len()) {
                return Err("Provide 2 to 5 DPI stages".into());
            }
            preview(&open_mouse(1)?, &stages, logo)?;
        }
        Some("preview") => {
            let args: Vec<_> = std::env::args().skip(2).collect();
            let [dpi, indicator, logo] = args.as_slice() else {
                return Err("Usage: m55-control preview <dpi> <indicator> <logo>".into());
            };
            preview(&open_mouse(1)?, &[stage(dpi, indicator)?], color(logo)?)?;
        }
        _ => println!("Usage: m55-control <status|monitor|watch|preview|cycle|side>"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_two_rgb_zones_by_channel() {
        assert_eq!(
            lighting(color("#123456").unwrap(), color("abcdef").unwrap()),
            [6, 0, 6, 0, 0, 0, 0x12, 0xab, 0x34, 0xcd, 0x56, 0xef]
        );
        assert!(color("12é56").is_err());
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
