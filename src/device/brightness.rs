//! M55 hardware brightness uses tenths of a percent.
use super::{command, hardware_mouse, property};
use hidapi::HidDevice;
use std::error::Error;

const BRIGHTNESS: u8 = 0x02;
const RANGE_ERROR: &str = "Enter a whole number from 0 to 100";
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn parse_percent(input: &str) -> Result<u16> {
    let value = input.trim();
    if value.len() > 3 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RANGE_ERROR.into());
    }
    let percent = value.parse::<u16>().map_err(|_| RANGE_ERROR)?;
    if percent > 100 {
        return Err(RANGE_ERROR.into());
    }
    Ok(percent)
}

fn checked(raw: u16) -> Result<u16> {
    if raw > 1000 {
        return Err("Unexpected brightness response".into());
    }
    Ok(raw)
}

pub(super) fn read(mouse: &HidDevice) -> Result<u16> {
    let raw = checked(property(mouse, BRIGHTNESS)?)?;
    Ok((raw + 5) / 10)
}

fn write_request(raw: u16) -> [u8; 5] {
    let [lo, hi] = raw.to_le_bytes();
    [1, BRIGHTNESS, 0, lo, hi]
}

fn apply(raw: u16, mut io: impl FnMut(&[u8]) -> Result<u16>) -> Result<()> {
    let get = [2, BRIGHTNESS];
    let old = checked(io(&get)?)?;
    if old == raw {
        return Ok(());
    }
    let mut write_verified = |value| -> Result<()> {
        io(&write_request(value))?;
        if io(&get)? != value {
            return Err("Brightness readback mismatch".into());
        }
        Ok(())
    };
    if let Err(error) = write_verified(raw) {
        // A missing reply can mean the write succeeded. Preserve the exact old value.
        if write_verified(old).is_err() {
            return Err(format!("{error}. Could not confirm previous brightness.").into());
        }
        return Err(error);
    }
    Ok(())
}

pub(crate) fn set(input: &str) -> Result<()> {
    let percent = parse_percent(input)?;
    let mouse = hardware_mouse()?;
    apply(percent * 10, |payload| command(&mouse, payload))?;
    println!("Brightness: {percent}%");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_percent_and_encodes_both_bytes() {
        for (text, bytes) in [
            ("0", [0, 0]),
            ("25", [250, 0]),
            ("50", [244, 1]),
            ("100", [232, 3]),
        ] {
            assert_eq!(
                write_request(parse_percent(text).unwrap() * 10),
                [1, 2, 0, bytes[0], bytes[1]]
            );
        }
        for invalid in ["", "-1", "101", "1000", "999999", "5.5", "20%"] {
            assert!(parse_percent(invalid).is_err());
        }
    }

    #[test]
    fn only_reads_when_unchanged_or_invalid() {
        for initial in [250, 1001] {
            let result = apply(250, |packet| {
                assert_eq!(packet, [2, 2]);
                Ok(initial)
            });
            assert_eq!(result.is_ok(), initial == 250);
        }
    }

    #[test]
    fn verifies_writes_and_restores_exact_value_on_failure() {
        for fault in ["none", "lost reply", "ignored write"] {
            let mut current = 735;
            let mut reads = 0;
            let result = apply(250, |packet| match packet {
                [2, 2] => {
                    reads += 1;
                    Ok(current)
                }
                [1, 2, 0, lo, hi] => {
                    let value = u16::from_le_bytes([*lo, *hi]);
                    if value == 250 && fault == "ignored write" {
                        return Ok(0);
                    }
                    current = value;
                    if value == 250 && fault == "lost reply" {
                        return Err("timeout".into());
                    }
                    Ok(0)
                }
                _ => panic!("unexpected command"),
            });
            assert!(reads >= 2);
            assert_eq!(result.is_ok(), fault == "none");
            assert_eq!(current, if fault == "none" { 250 } else { 735 });
        }
    }
}
