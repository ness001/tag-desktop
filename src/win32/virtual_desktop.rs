use std::ffi::c_void;
use std::io;
use windows::core::{IUnknown, Interface, GUID, HRESULT, HSTRING};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IServiceProvider, CLSCTX_LOCAL_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::Common::IObjectArray;

pub(super) const CLSID_IMMERSIVE_SHELL: GUID =
    GUID::from_u128(0xC2F03A33_21F5_47FA_B4BB_156362A2F239);
pub(super) const CLSID_VIRTUAL_DESKTOP_MANAGER_INTERNAL: GUID =
    GUID::from_u128(0xC5E0CDCA_7B6E_41B2_9FC4_D93975CC467B);

pub(super) struct ComVersion {
    pub manager_iid: GUID,
    pub desktop_iid: GUID,
    /// Vtable slot indices on `IVirtualDesktopManagerInternal`
    pub get_desktops_slot: usize,
    pub move_view_slot: usize,
    pub switch_desktop_slot: usize,
    pub set_desktop_name_slot: Option<usize>,
    /// Slot for `SetDesktopName` on Windows 11 24H2+ (build >= 26100) when IID is shared with 23H2
    pub set_desktop_name_slot_24h2: Option<usize>,
    /// Whether `GetDesktops` takes a leading `HMONITOR` parameter (Win11 21H2–22H2 early)
    pub get_desktops_takes_monitor: bool,
    /// Vtable slot index of `GetID(GUID *pGuid)` on `IVirtualDesktop`
    pub get_id_slot: usize,
}

pub(super) const VERSIONS: &[ComVersion] = &[
    // Windows 11 24H2 / 25H2 / 26H2 (26100+) and 23H2 late cumulative updates
    ComVersion {
        manager_iid: GUID::from_u128(0x53F5CA0B_158F_4124_900C_057158060B27),
        desktop_iid: GUID::from_u128(0x3F07F4BE_B107_441A_AF0F_39D82529072C),
        get_desktops_slot: 7,
        move_view_slot: 4,
        switch_desktop_slot: 9,
        set_desktop_name_slot: Some(15),
        set_desktop_name_slot_24h2: Some(16),
        get_desktops_takes_monitor: false,
        get_id_slot: 4,
    },
    // Windows 11 23H2 / 22H2 (22621.2215+)
    ComVersion {
        manager_iid: GUID::from_u128(0xA3175F2D_239C_4BD2_8AA0_EEBA8B0B138E),
        desktop_iid: GUID::from_u128(0x3F07F4BE_B107_441A_AF0F_39D82529072C),
        get_desktops_slot: 7,
        move_view_slot: 4,
        switch_desktop_slot: 9,
        set_desktop_name_slot: Some(15),
        set_desktop_name_slot_24h2: None,
        get_desktops_takes_monitor: false,
        get_id_slot: 4,
    },
    // Windows 11 21H2 / 22H2 early (22000–22621.2214)
    ComVersion {
        manager_iid: GUID::from_u128(0xB2F925B9_5A0F_4D2E_9F4D_2B1507593C10),
        desktop_iid: GUID::from_u128(0x536D3495_B208_4CC9_AE26_DE8111275BF8),
        get_desktops_slot: 7,
        move_view_slot: 4,
        switch_desktop_slot: 9,
        set_desktop_name_slot: Some(15),
        set_desktop_name_slot_24h2: None,
        get_desktops_takes_monitor: true,
        get_id_slot: 4,
    },
    // Windows 10 2004+ (IVirtualDesktopManagerInternal2)
    ComVersion {
        manager_iid: GUID::from_u128(0x0F3A72B0_4566_487E_9A33_4ED302F6D6CE),
        desktop_iid: GUID::from_u128(0xFF72FFDD_BE7E_43FC_9C03_AD81681E88E4),
        get_desktops_slot: 7,
        move_view_slot: 4,
        switch_desktop_slot: 9,
        set_desktop_name_slot: Some(14),
        set_desktop_name_slot_24h2: None,
        get_desktops_takes_monitor: false,
        get_id_slot: 4,
    },
    // Windows 10 (19041+)
    ComVersion {
        manager_iid: GUID::from_u128(0xF31574D6_B682_4CDC_BD56_1827860ABEC6),
        desktop_iid: GUID::from_u128(0xFF72FFDD_BE7E_43FC_9C03_AD81681E88E4),
        get_desktops_slot: 7,
        move_view_slot: 4,
        switch_desktop_slot: 9,
        set_desktop_name_slot: None,
        set_desktop_name_slot_24h2: None,
        get_desktops_takes_monitor: false,
        get_id_slot: 4,
    },
];

pub(super) struct ComGuard(bool);

impl ComGuard {
    pub(super) fn init() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self(hr.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

pub fn switch_to_guid(guid_str: &str) -> io::Result<()> {
    let target = parse_guid(guid_str)?;
    let _com = ComGuard::init();

    let service_provider: IServiceProvider =
        unsafe { CoCreateInstance(&CLSID_IMMERSIVE_SHELL, None, CLSCTX_LOCAL_SERVER) }
            .map_err(|e| io::Error::other(e.to_string()))?;

    for version in VERSIONS {
        let mut manager_ptr: *mut c_void = std::ptr::null_mut();
        let hr = unsafe {
            (Interface::vtable(&service_provider).QueryService)(
                Interface::as_raw(&service_provider),
                &CLSID_VIRTUAL_DESKTOP_MANAGER_INTERNAL,
                &version.manager_iid,
                &mut manager_ptr,
            )
        };
        if hr.is_err() || manager_ptr.is_null() {
            continue;
        }
        let manager = unsafe { IUnknown::from_raw(manager_ptr) };
        if switch_via_manager(&manager, version, &target).is_ok() {
            return Ok(());
        }
    }

    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "IVirtualDesktopManagerInternal interface unavailable on this Windows build",
    ))
}

fn switch_via_manager(manager: &IUnknown, version: &ComVersion, target: &GUID) -> io::Result<()> {
    let raw = manager.as_raw();
    let vtable = unsafe { *(raw as *const *const *const c_void) };

    let mut array_ptr: *mut c_void = std::ptr::null_mut();
    let hr = if version.get_desktops_takes_monitor {
        let get_desktops: unsafe extern "system" fn(
            *mut c_void,
            *mut c_void,
            *mut *mut c_void,
        ) -> HRESULT = unsafe { std::mem::transmute(*vtable.add(version.get_desktops_slot)) };
        unsafe { get_desktops(raw, std::ptr::null_mut(), &mut array_ptr) }
    } else {
        let get_desktops: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
            unsafe { std::mem::transmute(*vtable.add(version.get_desktops_slot)) };
        unsafe { get_desktops(raw, &mut array_ptr) }
    };
    if hr.is_err() || array_ptr.is_null() {
        return Err(io::Error::other(format!("GetDesktops failed: {hr:?}")));
    }
    let desktops = unsafe { IObjectArray::from_raw(array_ptr) };
    let count = unsafe { desktops.GetCount() }.map_err(|e| io::Error::other(e.to_string()))?;

    for i in 0..count {
        let mut desktop_ptr: *mut c_void = std::ptr::null_mut();
        let hr = unsafe {
            (Interface::vtable(&desktops).GetAt)(
                Interface::as_raw(&desktops),
                i,
                &version.desktop_iid,
                &mut desktop_ptr,
            )
        };
        if hr.is_err() || desktop_ptr.is_null() {
            continue;
        }
        let desktop = unsafe { IUnknown::from_raw(desktop_ptr) };
        let desktop_raw = desktop.as_raw();
        let desktop_vtable = unsafe { *(desktop_raw as *const *const *const c_void) };
        let get_id: unsafe extern "system" fn(*mut c_void, *mut GUID) -> HRESULT =
            unsafe { std::mem::transmute(*desktop_vtable.add(version.get_id_slot)) };
        let mut id = GUID::zeroed();
        if unsafe { get_id(desktop_raw, &mut id) }.is_ok() && id == *target {
            let switch_desktop: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT =
                unsafe { std::mem::transmute(*vtable.add(version.switch_desktop_slot)) };
            let hr = unsafe { switch_desktop(raw, desktop_raw) };
            return if hr.is_ok() {
                Ok(())
            } else {
                Err(io::Error::other(format!("SwitchDesktop failed: {hr:?}")))
            };
        }
    }

    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "target virtual desktop GUID not found",
    ))
}

pub fn set_desktop_name(guid_str: &str, name: &str) -> io::Result<()> {
    let target = parse_guid(guid_str)?;
    let _com = ComGuard::init();

    let service_provider: IServiceProvider =
        unsafe { CoCreateInstance(&CLSID_IMMERSIVE_SHELL, None, CLSCTX_LOCAL_SERVER) }
            .map_err(|e| io::Error::other(e.to_string()))?;

    for version in VERSIONS {
        let mut manager_ptr: *mut c_void = std::ptr::null_mut();
        let hr = unsafe {
            (Interface::vtable(&service_provider).QueryService)(
                Interface::as_raw(&service_provider),
                &CLSID_VIRTUAL_DESKTOP_MANAGER_INTERNAL,
                &version.manager_iid,
                &mut manager_ptr,
            )
        };
        if hr.is_err() || manager_ptr.is_null() {
            continue;
        }
        let manager = unsafe { IUnknown::from_raw(manager_ptr) };
        if set_name_via_manager(&manager, version, &target, name).is_ok() {
            return Ok(());
        }
    }

    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "SetDesktopName interface unavailable on this Windows build",
    ))
}

fn set_name_via_manager(
    manager: &IUnknown,
    version: &ComVersion,
    target: &GUID,
    name: &str,
) -> io::Result<()> {
    let slot = if super::registry::windows_build_number().is_some_and(|build| build >= 26_100) {
        version
            .set_desktop_name_slot_24h2
            .or(version.set_desktop_name_slot)
    } else {
        version.set_desktop_name_slot
    }
    .ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "SetDesktopName unsupported on this interface",
        )
    })?;

    let raw = manager.as_raw();
    let vtable = unsafe { *(raw as *const *const *const c_void) };

    let mut array_ptr: *mut c_void = std::ptr::null_mut();
    let hr = if version.get_desktops_takes_monitor {
        let get_desktops: unsafe extern "system" fn(
            *mut c_void,
            *mut c_void,
            *mut *mut c_void,
        ) -> HRESULT = unsafe { std::mem::transmute(*vtable.add(version.get_desktops_slot)) };
        unsafe { get_desktops(raw, std::ptr::null_mut(), &mut array_ptr) }
    } else {
        let get_desktops: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
            unsafe { std::mem::transmute(*vtable.add(version.get_desktops_slot)) };
        unsafe { get_desktops(raw, &mut array_ptr) }
    };
    if hr.is_err() || array_ptr.is_null() {
        return Err(io::Error::other(format!("GetDesktops failed: {hr:?}")));
    }
    let desktops = unsafe { IObjectArray::from_raw(array_ptr) };
    let count = unsafe { desktops.GetCount() }.map_err(|e| io::Error::other(e.to_string()))?;

    for i in 0..count {
        let mut desktop_ptr: *mut c_void = std::ptr::null_mut();
        let hr = unsafe {
            (Interface::vtable(&desktops).GetAt)(
                Interface::as_raw(&desktops),
                i,
                &version.desktop_iid,
                &mut desktop_ptr,
            )
        };
        if hr.is_err() || desktop_ptr.is_null() {
            continue;
        }
        let desktop = unsafe { IUnknown::from_raw(desktop_ptr) };
        let desktop_raw = desktop.as_raw();
        let desktop_vtable = unsafe { *(desktop_raw as *const *const *const c_void) };
        let get_id: unsafe extern "system" fn(*mut c_void, *mut GUID) -> HRESULT =
            unsafe { std::mem::transmute(*desktop_vtable.add(version.get_id_slot)) };
        let mut id = GUID::zeroed();
        if unsafe { get_id(desktop_raw, &mut id) }.is_ok() && id == *target {
            let set_name: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *mut c_void,
            ) -> HRESULT = unsafe { std::mem::transmute(*vtable.add(slot)) };
            let hname = HSTRING::from(name);
            let raw_hname = unsafe { *(&hname as *const HSTRING as *const *mut c_void) };
            let hr = unsafe { set_name(raw, desktop_raw, raw_hname) };
            drop(hname);
            return if hr.is_ok() {
                Ok(())
            } else {
                Err(io::Error::other(format!("SetDesktopName failed: {hr:?}")))
            };
        }
    }

    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "target virtual desktop GUID not found",
    ))
}

pub(super) fn parse_guid(value: &str) -> io::Result<GUID> {
    let trimmed = value
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(value.trim());
    let parts: Vec<&str> = trimmed.split('-').collect();
    if parts.len() != 5
        || parts[0].len() != 8
        || parts[1].len() != 4
        || parts[2].len() != 4
        || parts[3].len() != 4
        || parts[4].len() != 12
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid GUID format",
        ));
    }
    let data1 = u32::from_str_radix(parts[0], 16)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid GUID"))?;
    let data2 = u16::from_str_radix(parts[1], 16)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid GUID"))?;
    let data3 = u16::from_str_radix(parts[2], 16)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid GUID"))?;
    let tail = format!("{}{}", parts[3], parts[4]);
    let mut data4 = [0u8; 8];
    for (i, slot) in data4.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&tail[i * 2..i * 2 + 2], 16)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid GUID"))?;
    }
    Ok(GUID::from_values(data1, data2, data3, data4))
}

#[cfg(test)]
mod tests {
    use super::parse_guid;
    use windows::core::GUID;

    #[test]
    fn parses_braced_registry_guid() {
        let parsed = parse_guid("{00112233-4455-6677-8899-AABBCCDDEEFF}").unwrap();
        assert_eq!(
            parsed,
            GUID::from_values(
                0x00112233,
                0x4455,
                0x6677,
                [0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]
            )
        );
    }

    #[test]
    fn rejects_invalid_guid_string() {
        assert!(parse_guid("not-a-guid").is_err());
        assert!(parse_guid("{00112233-4455-6677-8899-AABBCCDDEEF}").is_err());
    }
}
