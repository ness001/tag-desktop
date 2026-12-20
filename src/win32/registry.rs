use std::io;
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::{
            RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_BINARY,
            REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
        },
    },
};

const ROOT: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VirtualDesktops";
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
fn error(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}

fn open(path: &str, access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> io::Result<Key> {
    let mut key = HKEY::default();
    let path = wide(path);
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(path.as_ptr()),
            0,
            access,
            &mut key,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(Key(key))
    } else {
        Err(error(status.0))
    }
}

fn value(key: &Key, name: &str) -> io::Result<(u32, Vec<u8>)> {
    let name = wide(name);
    let mut ty = REG_VALUE_TYPE(0);
    let mut len = 0;
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut ty),
            None,
            Some(&mut len),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(error(status.0));
    }
    let mut data = vec![0; len as usize];
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut ty),
            Some(data.as_mut_ptr()),
            Some(&mut len),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(error(status.0));
    }
    data.truncate(len as usize);
    Ok((ty.0, data))
}

pub fn read_desktop_values() -> io::Result<(Vec<u8>, Option<Vec<u8>>)> {
    let key = open(ROOT, KEY_READ)?;
    let (ty, ids) = value(&key, "VirtualDesktopIDs")?;
    if ty != REG_BINARY.0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "VirtualDesktopIDs is not REG_BINARY",
        ));
    }
    let current = match value(&key, "CurrentVirtualDesktop") {
        Ok((kind, bytes)) if kind == REG_BINARY.0 => Some(bytes),
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "CurrentVirtualDesktop is not REG_BINARY",
            ))
        }
        Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND.0 as i32) => None,
        Err(e) => return Err(e),
    };
    Ok((ids, current))
}

pub fn read_desktop_name(guid: &str) -> io::Result<Option<String>> {
    let key = match open(&format!("{ROOT}\\Desktops\\{guid}"), KEY_READ) {
        Ok(key) => key,
        Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND.0 as i32) => return Ok(None),
        Err(e) => return Err(e),
    };
    match value(&key, "Name") {
        Ok((kind, bytes)) if kind == REG_SZ.0 => {
            let (words, _) = bytes.as_chunks::<2>();
            let words: Vec<u16> = words
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .take_while(|c| *c != 0)
                .collect();
            Ok(Some(String::from_utf16_lossy(&words)))
        }
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "desktop Name is not REG_SZ",
        )),
        Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND.0 as i32) => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn write_desktop_name(guid: &str, value: &str) -> io::Result<()> {
    let path = wide(&format!("{ROOT}\\Desktops\\{guid}"));
    let mut key = HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(path.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(error(status.0));
    }
    let key = Key(key);
    let name = wide("Name");
    let data: Vec<u8> = wide(value).into_iter().flat_map(u16::to_le_bytes).collect();
    let status = unsafe { RegSetValueExW(key.0, PCWSTR(name.as_ptr()), 0, REG_SZ, Some(&data)) };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(error(status.0))
    }
}

pub fn windows_build_number() -> Option<u32> {
    let mut key = HKEY::default();
    let path = wide("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(path.as_ptr()),
            0,
            KEY_READ,
            &mut key,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let key = Key(key);
    let (kind, bytes) = value(&key, "CurrentBuildNumber").ok()?;
    if kind != REG_SZ.0 {
        return None;
    }
    let (words, _) = bytes.as_chunks::<2>();
    let words: Vec<u16> = words
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|c| *c != 0)
        .collect();
    String::from_utf16_lossy(&words).trim().parse().ok()
}

pub fn open_watch_key() -> io::Result<isize> {
    let key = open(ROOT, KEY_READ)?;
    let raw = key.0 .0 as isize;
    std::mem::forget(key);
    Ok(raw)
}
pub fn close_raw_key(raw: isize) {
    unsafe {
        let _ = RegCloseKey(HKEY(raw as *mut _));
    }
}
