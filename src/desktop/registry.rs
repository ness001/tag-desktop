use std::{collections::BTreeSet, io};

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

fn assign_unique_colors(settings: &mut Settings, guids: &[String]) {
    let mut saved_colors = std::collections::BTreeMap::new();
    let mut unavailable_colors = BTreeSet::new();
    for guid in guids {
        if let Some(preference) = settings.desktops.get(guid) {
            if let Ok(color) = crate::config::normalize_color(&preference.color) {
                if unavailable_colors.insert(color.clone()) {
                    saved_colors.insert(guid.clone(), color);
                }
            }
        }
    }

    for guid in guids {
        if let Some(color) = saved_colors.remove(guid) {
            unavailable_colors.remove(&color);
        }
        let preference = settings.ensure_desktop_avoiding(guid, "", &unavailable_colors);
        if !unavailable_colors.contains(&preference.color) {
            unavailable_colors.insert(preference.color);
        }
    }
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
    assign_unique_colors(settings, &guids);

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
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "desktop name cannot be empty",
        ));
    }
    if crate::win32::virtual_desktop::set_desktop_name(guid, trimmed).is_err() {
        return winreg::write_desktop_name(guid, trimmed);
    }
    Ok(())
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

pub fn sync_desktop_names_all(state: &DesktopState) -> io::Result<()> {
    for desktop in &state.desktops {
        set_desktop_name(&desktop.guid, &desktop.name)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{assign_unique_colors, format_guid, resolve_active_index};
    use crate::config::Settings;
    use std::collections::BTreeSet;

    #[test]
    fn duplicate_saved_colors_are_reassigned_in_desktop_order() {
        let mut settings = Settings::default();
        settings
            .set_desktops(&[
                ("{A}".into(), "A".into(), "#4F46E5".into()),
                ("{B}".into(), "B".into(), "#4F46E5".into()),
                ("{C}".into(), "C".into(), "#4F46E5".into()),
            ])
            .unwrap();
        let guids = vec!["{A}".into(), "{B}".into(), "{C}".into()];

        assign_unique_colors(&mut settings, &guids);

        let colors: BTreeSet<_> = guids
            .iter()
            .map(|guid| settings.desktops[guid].color.clone())
            .collect();
        assert_eq!(colors.len(), guids.len());
        assert_eq!(settings.desktops["{A}"].color, "#4F46E5");
    }

    #[test]
    fn preserves_unique_saved_colors_even_when_later_in_order() {
        let mut settings = Settings::default();
        settings
            .set_desktops(&[("{B}".into(), "B".into(), "#2563EB".into())])
            .unwrap();

        assign_unique_colors(&mut settings, &["{A}".into(), "{B}".into()]);

        assert_eq!(settings.desktops["{B}"].color, "#2563EB");
        assert_ne!(settings.desktops["{A}"].color, "#2563EB");
    }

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
