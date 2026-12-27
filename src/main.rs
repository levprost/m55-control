//! Command-line entry point for M55 Control.
mod device;
mod profile;
mod session;
mod ui;

use device::{Side, select_side};
use profile::{color, stage};
use session::{preview, watch};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("status") => device::status()?,
        Some("brightness") => {
            let mut args = std::env::args().skip(2);
            match (args.next(), args.next()) {
                (Some(value), None) => device::brightness::set(&value)?,
                _ => return Err("Usage: m55-control brightness <0-100>".into()),
            }
        }
        Some("side") => {
            let side = match std::env::args().nth(2).as_deref() {
                Some("left") => Side::Left,
                Some("right") => Side::Right,
                _ => return Err("Usage: m55-control side <left|right>".into()),
            };
            select_side(side)?;
        }
        None | Some("game") => ui::run(false)?,
        Some("monitor") => ui::run(true)?,
        Some("watch") => watch(&device::open_mouse(2)?, None, || Ok(()))?,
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
            preview(&stages, logo)?;
        }
        Some("preview") => {
            let args: Vec<_> = std::env::args().skip(2).collect();
            let [dpi, indicator, logo] = args.as_slice() else {
                return Err("Usage: m55-control preview <dpi> <indicator> <logo>".into());
            };
            preview(&[stage(dpi, indicator)?], color(logo)?)?;
        }
        _ => {
            println!("Usage: m55-control <status|monitor|game|brightness|watch|preview|cycle|side>")
        }
    }
    Ok(())
}
