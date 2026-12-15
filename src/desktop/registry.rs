use std::io;

use crate::{
    config::Settings,
    desktop::model::{DesktopInfo, DesktopState},
    win32::registry as winreg,
};

pub fn format_guid(bytes: &[u8]) -> io::Result<String> {
    if bytes.len() != 16 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "GUID must contain 16 bytes",
        ));
    }
    let a = u32::from_le_bytes(bytes[0..4].try_into().expect("validated length"));
    let b = u16::from_le_bytes(bytes[4..6].try_into().expect("validated length"));
    let c = u16::from_le_bytes(bytes[6..8].try_into().expect("validated length"));
    Ok(format!(
        "{{{a:08X}-{b:04X}-{c:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    ))
}

pub fn read_state(settings: &mut Settings) -> io::Result<DesktopState> {
    let (ids, current) = winreg::read_desktop_values()?;
    if ids.len() % 16 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "VirtualDesktopIDs length is not divisible by 16",
        ));
    }
    let (guid_bytes, _) = ids.as_chunks::<16>();
    let guids: Vec<String> = guid_bytes
        .iter()
        .map(|bytes| format_guid(bytes))
        .collect::<io::Result<_>>()?;
    if !guids.is_empty() {
        settings.retain_desktops(&guids);
    }
    let active_index = resolve_active_index(&guids, current.as_deref());
    let mut desktops = Vec::with_capacity(guids.len());
    for (index, guid) in guids.into_iter().enumerate() {
        let registry_name = winreg::read_desktop_name(&guid)?.unwrap_or_default();
        let fallback_name = if registry_name.trim().is_empty() {
            format!("Desktop {}", index + 1)
        } else {
            registry_name.trim().to_owned()
        };
        let preference = settings.ensure_desktop(&guid, &fallback_name);
        desktops.push(DesktopInfo {
            guid,
            index,
            name: preference.name,
            color: preference.color,
        });
    }
    Ok(DesktopState {
        desktops,
        active_index,
    })
}

fn resolve_active_index(guids: &[String], current: Option<&[u8]>) -> Option<usize> {
    let current_guid = format_guid(current.filter(|bytes| bytes.len() == 16)?).ok()?;
    guids.iter().position(|guid| guid == &current_guid)
}

pub fn set_desktop_name(guid: &str, name: &str) -> io::Result<()> {
    if name.trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "desktop name cannot be empty",
        ));
    }
    winreg::write_desktop_name(guid, name.trim())
}

pub fn sync_desktop_names(state: &DesktopState) -> io::Result<()> {
    for desktop in &state.desktops {
        let registry_name = winreg::read_desktop_name(&desktop.guid)?;
        if registry_name.as_deref().map(str::trim) != Some(desktop.name.as_str()) {
            set_desktop_name(&desktop.guid, &desktop.name)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{format_guid, resolve_active_index};
    #[test]
    fn formats_mixed_endian_guid() {
        let bytes = [
            0x33, 0x22, 0x11, 0x00, 0x55, 0x44, 0x77, 0x66, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD,
            0xEE, 0xFF,
        ];
        assert_eq!(
            format_guid(&bytes).unwrap(),
            "{00112233-4455-6677-8899-AABBCCDDEEFF}"
        );
    }
    #[test]
    fn rejects_bad_guid_length() {
        assert!(format_guid(&[0; 15]).is_err());
    }

    #[test]
    fn resolves_current_guid_to_its_desktop_index() {
        let guid = format_guid(&[0; 16]).unwrap();
        let guids = vec!["{OTHER}".to_owned(), guid.clone()];
        assert_eq!(resolve_active_index(&guids, Some(&[0; 16])), Some(1));
    }

    #[test]
    fn unknown_or_invalid_current_guid_has_no_active_index() {
        let guids = vec![format_guid(&[0; 16]).unwrap()];
        assert_eq!(resolve_active_index(&guids, None), None);
        assert_eq!(resolve_active_index(&guids, Some(&[0; 15])), None);
        assert_eq!(resolve_active_index(&guids, Some(&[1; 16])), None);
        assert_eq!(resolve_active_index(&[], Some(&[0; 16])), None);
    }
}
