pub mod autostart;
pub mod dialog;
pub mod hotkey;
pub mod overlay;
pub mod registry;
pub mod window;

use std::io;
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS},
        System::Threading::CreateMutexW,
        UI::Controls::{InitCommonControlsEx, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX},
    },
};

pub fn initialize_common_controls() -> bool {
    let controls = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_STANDARD_CLASSES,
    };
    unsafe { InitCommonControlsEx(&controls).as_bool() }
}

pub struct InstanceGuard(windows::Win32::Foundation::HANDLE);
impl Drop for InstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
pub fn single_instance() -> io::Result<Option<InstanceGuard>> {
    let name: Vec<u16> = "Local\\TagDesktopSingleInstanceMutex\0"
        .encode_utf16()
        .collect();
    let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }
        .map_err(|e| io::Error::other(e.to_string()))?;
    if unsafe { windows::Win32::Foundation::GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(handle);
        }
        Ok(None)
    } else {
        Ok(Some(InstanceGuard(handle)))
    }
}
