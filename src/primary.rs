//! Windows primary mouse button setting, shared by all mice.
use std::{io, ptr::null_mut};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_SWAPBUTTON, SPI_SETMOUSEBUTTONSWAP, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE,
    SystemParametersInfoW,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Primary {
    Left,
    Right,
}

impl Primary {
    pub(crate) fn current() -> Self {
        if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } == 0 {
            Self::Left
        } else {
            Self::Right
        }
    }

    pub(crate) fn set(self) -> io::Result<()> {
        if self == Self::current() {
            return Ok(());
        }
        let success = unsafe {
            SystemParametersInfoW(
                SPI_SETMOUSEBUTTONSWAP,
                (self == Self::Right) as u32,
                null_mut(),
                SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
            )
        };
        if success == 0 {
            return Err(io::Error::last_os_error());
        }
        if Self::current() != self {
            return Err(io::Error::other(
                "Windows did not confirm the primary button",
            ));
        }
        Ok(())
    }
}
