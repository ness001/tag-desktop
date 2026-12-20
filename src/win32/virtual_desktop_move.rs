use std::ffi::c_void;
use std::io;

use windows::core::{IUnknown, Interface, GUID, HRESULT};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, IServiceProvider, CLSCTX_LOCAL_SERVER};
use windows::Win32::UI::Shell::Common::IObjectArray;

use super::virtual_desktop::{
    parse_guid, ComGuard, ComVersion, CLSID_IMMERSIVE_SHELL,
    CLSID_VIRTUAL_DESKTOP_MANAGER_INTERNAL, VERSIONS,
};

const IID_APPLICATION_VIEW_COLLECTION: GUID =
    GUID::from_u128(0x1841C6D7_4F9D_42C0_AF41_8747538F10E5);
const GET_VIEW_FOR_HWND_SLOT: usize = 6;

pub fn move_window_to_guid(window_id: usize, guid_str: &str) -> io::Result<()> {
    let target = parse_guid(guid_str)?;
    let _com = ComGuard::init();

    let service_provider: IServiceProvider =
        unsafe { CoCreateInstance(&CLSID_IMMERSIVE_SHELL, None, CLSCTX_LOCAL_SERVER) }
            .map_err(|e| io::Error::other(e.to_string()))?;

    let view = get_application_view(&service_provider, HWND(window_id as *mut c_void))?;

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
        if move_view_via_manager(&manager, version, &view, &target).is_ok() {
            return Ok(());
        }
    }

    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "MoveViewToDesktop interface unavailable on this Windows build",
    ))
}

fn get_application_view(service_provider: &IServiceProvider, hwnd: HWND) -> io::Result<IUnknown> {
    let mut collection_ptr: *mut c_void = std::ptr::null_mut();
    let hr = unsafe {
        (Interface::vtable(service_provider).QueryService)(
            Interface::as_raw(service_provider),
            &IID_APPLICATION_VIEW_COLLECTION,
            &IID_APPLICATION_VIEW_COLLECTION,
            &mut collection_ptr,
        )
    };
    if hr.is_err() || collection_ptr.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("IApplicationViewCollection unavailable: {hr:?}"),
        ));
    }
    let collection = unsafe { IUnknown::from_raw(collection_ptr) };
    let raw = collection.as_raw();
    let vtable = unsafe { *(raw as *const *const *const c_void) };
    let get_view: unsafe extern "system" fn(*mut c_void, HWND, *mut *mut c_void) -> HRESULT =
        unsafe { std::mem::transmute(*vtable.add(GET_VIEW_FOR_HWND_SLOT)) };
    let mut view_ptr: *mut c_void = std::ptr::null_mut();
    let hr = unsafe { get_view(raw, hwnd, &mut view_ptr) };
    if hr.is_err() || view_ptr.is_null() {
        return Err(io::Error::other(format!("GetViewForHwnd failed: {hr:?}")));
    }
    Ok(unsafe { IUnknown::from_raw(view_ptr) })
}

fn move_view_via_manager(
    manager: &IUnknown,
    version: &ComVersion,
    view: &IUnknown,
    target: &GUID,
) -> io::Result<()> {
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
            let move_view: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *mut c_void,
            ) -> HRESULT = unsafe { std::mem::transmute(*vtable.add(version.move_view_slot)) };
            let hr = unsafe { move_view(raw, view.as_raw(), desktop_raw) };
            return if hr.is_ok() {
                Ok(())
            } else {
                Err(io::Error::other(format!(
                    "MoveViewToDesktop failed: {hr:?}"
                )))
            };
        }
    }

    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "target virtual desktop GUID not found",
    ))
}
