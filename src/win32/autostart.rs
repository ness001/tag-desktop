use std::io;
use windows::{
    core::PCWSTR,
    Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, KEY_WRITE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    },
};

const PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE: &str = "TagDesktop";
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn err(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}

pub fn enabled() -> io::Result<bool> {
    let path = wide(PATH);
    let mut key = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(path.as_ptr()),
            0,
            KEY_READ,
            &mut key,
        )
    };
    if status != ERROR_SUCCESS {
        return if status == ERROR_FILE_NOT_FOUND {
            Ok(false)
        } else {
            Err(err(status.0))
        };
    }
    let key = Key(key);
    let name = wide(VALUE);
    let mut size = 0;
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            PCWSTR(name.as_ptr()),
            None,
            None,
            None,
            Some(&mut size),
        )
    };
    if status == ERROR_SUCCESS {
        Ok(true)
    } else if status == ERROR_FILE_NOT_FOUND {
        Ok(false)
    } else {
        Err(err(status.0))
    }
}

pub fn set_enabled(enabled: bool) -> io::Result<()> {
    let path = wide(PATH);
    let mut key = HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(path.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE | KEY_WRITE,
            None,
            &mut key,
            None,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(err(status.0));
    }
    let key = Key(key);
    let name = wide(VALUE);
    if !enabled {
        let status = unsafe { RegDeleteValueW(key.0, PCWSTR(name.as_ptr())) };
        return if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(err(status.0))
        };
    }
    let exe = std::env::current_exe()?;
    let quoted = format!("\"{}\"", exe.display());
    let data: Vec<u16> = quoted.encode_utf16().chain(Some(0)).collect();
    let status = unsafe {
        RegSetValueExW(
            key.0,
            PCWSTR(name.as_ptr()),
            0,
            REG_SZ,
            Some(
                &data
                    .iter()
                    .flat_map(|unit| unit.to_le_bytes())
                    .collect::<Vec<_>>(),
            ),
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(err(status.0))
    }
}
