//! Appearance preferences are independent of the mouse and its profile.
use super::*;
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) enum Theme {
    #[default]
    Dark,
    Light,
}

impl Theme {
    fn parse(value: &str) -> Self {
        match value.trim() {
            "light" => Self::Light,
            _ => Self::Dark,
        }
    }

    pub fn load() -> Self {
        crate::profile::profile_path()
            .ok()
            .and_then(|path| std::fs::read_to_string(path.with_file_name("theme.txt")).ok())
            .map(|s| Self::parse(&s))
            .unwrap_or_default()
    }

    pub fn save(self) -> Result<()> {
        let path = crate::profile::profile_path()?.with_file_name("theme.txt");
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, if self == Self::Light { "light" } else { "dark" })?;
        Ok(())
    }

    pub fn caption(self, window: HWND) {
        let dark = i32::from(self == Self::Dark);
        let caption = draw::bgr(self.palette().bg);
        unsafe {
            // Older Windows builds may ignore the title bar hint.
            DwmSetWindowAttribute(
                window,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&dark as *const i32).cast(),
                4,
            );
            DwmSetWindowAttribute(
                window,
                DWMWA_CAPTION_COLOR as u32,
                (&caption as *const u32).cast(),
                4,
            );
        }
    }

    pub fn palette(self) -> Palette {
        match self {
            Self::Dark => Palette {
                bg: 0x101317,
                panel: 0x191e24,
                field: 0x20262e,
                border: 0x303842,
                text: 0xf1f5f8,
                dim: 0xa2acba,
                accent: 0x61e3c2,
                tint: 0x183831,
                on_accent: 0x092e28,
                error: 0xff9f94,
                ring: 0x252d35,
            },
            Self::Light => Palette {
                bg: 0xfafbfd,
                panel: 0xeff3f6,
                field: 0xffffff,
                border: 0xd3dce4,
                text: 0x17232f,
                dim: 0x536273,
                accent: 0x007864,
                tint: 0xdaf5ed,
                on_accent: 0xffffff,
                error: 0xb33029,
                ring: 0xdfe7ec,
            },
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub bg: u32,
    pub panel: u32,
    pub field: u32,
    pub border: u32,
    pub text: u32,
    pub dim: u32,
    pub accent: u32,
    pub tint: u32,
    pub on_accent: u32,
    pub error: u32,
    pub ring: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dark_is_the_default_and_unknown_preferences_are_safe() {
        assert_eq!(Theme::default(), Theme::Dark);
        for value in ["", "dark", "unknown"] {
            assert_eq!(Theme::parse(value), Theme::Dark);
        }
        assert_eq!(Theme::parse("light\r\n"), Theme::Light);
    }
}
