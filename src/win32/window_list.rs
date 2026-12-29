use std::io;
use std::path::Path;

use windows::{
    core::{GUID, PWSTR},
    Win32::{
        Foundation::{CloseHandle, BOOL, HWND, LPARAM},
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
                COINIT_APARTMENTTHREADED,
            },
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Shell::{IVirtualDesktopManager, VirtualDesktopManager},
            WindowsAndMessaging::{
                EnumWindows, GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
                GetWindowThreadProcessId, IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
            },
        },
    },
};

use crate::app::layout::OpenWindow;

struct ComGuard(bool);

impl ComGuard {
    fn init() -> Self {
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

struct EnumContext {
    manager: IVirtualDesktopManager,
    self_pid: u32,
    windows: Vec<OpenWindow>,
}

pub fn list_open_windows() -> io::Result<Vec<OpenWindow>> {
    let _com = ComGuard::init();
    let manager: IVirtualDesktopManager =
        unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| io::Error::other(e.to_string()))?;
    let mut ctx = EnumContext {
        manager,
        self_pid: std::process::id(),
        windows: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_proc),
            LPARAM(&mut ctx as *mut EnumContext as isize),
        );
    }
    Ok(ctx.windows)
}

pub fn describe_window(window_id: usize) -> io::Result<Option<OpenWindow>> {
    let _com = ComGuard::init();
    let manager: IVirtualDesktopManager =
        unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| io::Error::other(e.to_string()))?;
    let hwnd = HWND(window_id as *mut std::ffi::c_void);
    Ok(unsafe { describe_hwnd(&manager, std::process::id(), hwnd, true) })
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumContext);
    if let Some(window) = describe_hwnd(&ctx.manager, ctx.self_pid, hwnd, false) {
        ctx.windows.push(window);
    }
    BOOL(1)
}

unsafe fn describe_hwnd(
    manager: &IVirtualDesktopManager,
    self_pid: u32,
    hwnd: HWND,
    allow_empty_title: bool,
) -> Option<OpenWindow> {
    if !IsWindowVisible(hwnd).as_bool() {
        return None;
    }
    if GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.0.is_null()) {
        return None;
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return None;
    }
    let title_len = GetWindowTextLengthW(hwnd);
    if title_len <= 0 && !allow_empty_title {
        return None;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || pid == self_pid {
        return None;
    }
    let desktop_id = manager.GetWindowDesktopId(hwnd).ok()?;
    if desktop_id == GUID::zeroed() {
        return None;
    }
    let exe = process_exe_name(pid)?;
    let title = if title_len > 0 {
        let mut title_buf = vec![0u16; (title_len + 1) as usize];
        let copied = GetWindowTextW(hwnd, &mut title_buf);
        if copied > 0 {
            String::from_utf16_lossy(&title_buf[..copied as usize])
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    Some(OpenWindow {
        id: hwnd.0 as usize,
        exe,
        title,
        desktop_guid: format_guid(&desktop_id),
    })
}

fn process_exe_name(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buffer = vec![0u16; 1024];
    let mut size = buffer.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut size,
        )
    };
    unsafe {
        let _ = CloseHandle(handle);
    }
    ok.ok()?;
    let full = String::from_utf16_lossy(&buffer[..size as usize]);
    Path::new(&full)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

fn format_guid(g: &GUID) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7],
    )
}
