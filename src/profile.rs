//! Profile format, validation and local storage.
use std::{error::Error, path::PathBuf};

const DEFAULTS: [&str; 5] = [
    "800=FF0000",
    "1500=FFFFFF",
    "3000=00FF00",
    "6000=800080",
    "9000=FFBF00",
];
pub(crate) fn color(hex: &str) -> Result<[u8; 3], Box<dyn Error>> {
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Expected a six-digit RGB color".into());
    }
    let value = u32::from_str_radix(hex, 16)?.to_be_bytes();
    Ok([value[1], value[2], value[3]])
}

pub(crate) struct Stage {
    pub(crate) dpi: u16,
    pub(crate) indicator: [u8; 3],
}

pub(crate) fn stage(dpi: &str, indicator: &str) -> Result<Stage, Box<dyn Error>> {
    let dpi = dpi.parse::<u16>()?;
    if !(200..=12400).contains(&dpi) {
        return Err("DPI must be between 200 and 12400".into());
    }
    Ok(Stage {
        dpi,
        indicator: color(indicator)?,
    })
}

pub(crate) struct Profile {
    pub(crate) stages: [Stage; 5],
    pub(crate) logo: [u8; 3],
    pub(crate) side_selection: bool,
}

impl Profile {
    pub(crate) fn load() -> Result<Self, Box<dyn Error>> {
        match std::fs::read_to_string(profile_path()?) {
            Ok(value) => Self::parse(&value),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Self::parse(&format!("00FFFF\n{}", DEFAULTS.join("\n")))
            }
            Err(e) => Err(e.into()),
        }
    }

    pub(crate) fn save(value: &str) -> Result<Self, Box<dyn Error>> {
        let profile = Self::parse(value)?;
        let path = profile_path()?;
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, value)?;
        Ok(profile)
    }

    pub(crate) fn allow_side_changes(enabled: bool) -> Result<Self, Box<dyn Error>> {
        let current = Self::load()?;
        let mut data = hex(current.logo);
        for stage in current.stages {
            data.push_str(&format!("\n{}={}", stage.dpi, hex(stage.indicator)));
        }
        if enabled {
            data.push_str("\nside_selection=on");
        }
        Self::save(&data)
    }

    pub(crate) fn parse(value: &str) -> Result<Self, Box<dyn Error>> {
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

pub(crate) fn profile_path() -> Result<PathBuf, Box<dyn Error>> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing LOCALAPPDATA")?)
            .join("M55 Control")
            .join("profile.txt"),
    )
}

pub(crate) fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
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
