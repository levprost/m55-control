//! Hardware DPI and indicator settings, independent of software-mode lighting.
use super::{command_value, hardware_mouse};
use hidapi::HidDevice;
use std::error::Error;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const STAGE: u8 = 0x1e;
const LIVE: [u8; 2] = [0x21, 0x22];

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

type Reply = [u8; 3];
type Transport<'a> = dyn FnMut(&[u8]) -> Result<Reply> + 'a;

fn number(io: &mut Transport, id: u8) -> Result<u16> {
    let [lo, hi, _] = io(&[2, id])?;
    Ok(u16::from_le_bytes([lo, hi]))
}

// The combined property updates X on the tested M55. Y needs its own write.
// The fourth slot reports conflicting axis data. Do not extrapolate beyond 1-3.
fn stage_axes(stage: u16) -> Option<[u8; 2]> {
    match stage {
        1 => Some([0x18, 0x24]),
        2 => Some([0x19, 0x26]),
        3 => Some([0x1a, 0x28]),
        _ => None,
    }
}

pub(crate) struct Snapshot {
    pub stage: u16,
    pub live: [u16; 2],
    pub saved: Option<[u16; 2]>,
    pub indicator: [u8; 3],
}

fn axes(io: &mut Transport, ids: [u8; 2]) -> Result<[u16; 2]> {
    Ok([number(io, ids[0])?, number(io, ids[1])?])
}

fn check_stage(io: &mut Transport, expected: u16) -> Result<()> {
    if number(io, STAGE)? != expected {
        return Err("DPI stage changed. Refresh and try again.".into());
    }
    Ok(())
}

fn snapshot(io: &mut Transport, stage: u16) -> Result<Snapshot> {
    let color = indicator_property(stage).ok_or("Unsupported DPI stage")?;
    let live = axes(io, LIVE)?;
    let saved = stage_axes(stage).map(|ids| axes(io, ids)).transpose()?;
    let indicator = indicator_rgb(io(&[2, color])?);
    check_stage(io, stage)?;
    Ok(Snapshot {
        stage,
        live,
        saved,
        indicator,
    })
}

pub(super) fn read(mouse: &HidDevice, stage: u16) -> Result<Snapshot> {
    snapshot(&mut |p| command_value(mouse, p), stage)
}

fn write_axis(io: &mut Transport, id: u8, value: u16) -> Result<()> {
    let [lo, hi] = value.to_le_bytes();
    io(&[1, id, 0, lo, hi])?;
    Ok(())
}

fn apply(io: &mut Transport, stage: u16, dpi: u16, rgb: [u8; 3]) -> Result<()> {
    let color = indicator_property(stage).ok_or("Unsupported DPI stage")?;
    let original = snapshot(io, stage)?;
    let mut saved_changed = [false; 2];
    let mut live_changed = [false; 2];
    let mut color_changed = false;
    let result = (|| -> Result<()> {
        if let (Some(ids), Some(saved)) = (stage_axes(stage), original.saved) {
            for i in 0..2 {
                if saved[i] != dpi {
                    saved_changed[i] = true;
                    write_axis(io, ids[i], dpi)?;
                }
            }
            if original.indicator != rgb {
                color_changed = true;
                io(&indicator_request(color, rgb))?;
            }
        }
        check_stage(io, stage)?;
        for i in 0..2 {
            if number(io, LIVE[i])? != dpi {
                live_changed[i] = true;
                write_axis(io, LIVE[i], dpi)?;
            }
        }
        let after = snapshot(io, stage)?;
        if after.live != [dpi; 2]
            || after
                .saved
                .is_some_and(|s| s != [dpi; 2] || after.indicator != rgb)
        {
            return Err("DPI or indicator readback mismatch".into());
        }
        Ok(())
    })();
    if let Err(error) = result {
        // A timeout may happen after a write took effect. Attempt every undo,
        // but never restore live sensitivity onto a newly selected stage.
        let mut failed = false;
        if let (Some(ids), Some(saved)) = (stage_axes(stage), original.saved) {
            for i in 0..2 {
                if saved_changed[i] {
                    failed |= write_axis(io, ids[i], saved[i]).is_err();
                }
            }
            if color_changed {
                failed |= io(&indicator_request(color, original.indicator)).is_err();
            }
        }
        match number(io, STAGE) {
            Ok(current) if current == stage => {
                for i in 0..2 {
                    if live_changed[i] || saved_changed[i] {
                        failed |= write_axis(io, LIVE[i], original.live[i]).is_err();
                    }
                }
            }
            Ok(_) => {}
            Err(_) => failed = true,
        }
        if failed {
            return Err(format!("{error}. Restore incomplete. Check mouse settings.").into());
        }
        return Err(error);
    }
    Ok(())
}

pub(crate) fn hardware_dpi(stage: u16, dpi: u16, rgb: [u8; 3]) -> Result<()> {
    let mouse = hardware_mouse()?;
    apply(&mut |p| command_value(&mouse, p), stage, dpi, rgb)
}

#[cfg(test)]
mod tests;
