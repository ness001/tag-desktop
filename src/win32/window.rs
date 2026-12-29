use std::io;
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WAIT_FAILED, WAIT_TIMEOUT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DeregisterShellHookWindow, DispatchMessageW,
            MsgWaitForMultipleObjectsEx, PeekMessageW, PostMessageW, RegisterClassW,
            RegisterShellHookWindow, RegisterWindowMessageW, TranslateMessage, CS_HREDRAW,
            CS_VREDRAW, HSHELL_REDRAW, HSHELL_WINDOWCREATED, HSHELL_WINDOWDESTROYED, MSG,
            MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, WM_APP, WM_DESTROY, WM_QUIT, WNDCLASSW,
            WS_OVERLAPPED,
        },
    },
};

pub const WM_REGISTRY_CHANGED: u32 = WM_APP + 1;
pub const WM_APP_EVENT: u32 = WM_APP + 2;

#[derive(Clone, Copy)]
pub struct WakeHandle(usize);
impl WakeHandle {
    pub fn post(&self, message: u32) {
        unsafe {
            let _ = PostMessageW(HWND(self.0 as *mut _), message, WPARAM(0), LPARAM(0));
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PumpEvent {
    Messages,
    RegistryChanged,
    AppEvent,
    TaskbarCreated,
    Timeout,
    Quit,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShellWindowEvent {
    Created(usize),
    TitleChanged(usize),
    Destroyed(usize),
}

pub struct HiddenWindow {
    pub(crate) hwnd: HWND,
    taskbar_created: u32,
    shell_hook: u32,
    shell_hook_registered: bool,
    shell_events: Vec<ShellWindowEvent>,
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        if self.shell_hook_registered {
            unsafe {
                let _ = DeregisterShellHookWindow(self.hwnd);
            }
        }
    }
}

impl HiddenWindow {
    pub fn create() -> io::Result<Self> {
        unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if msg == WM_DESTROY {
                windows::Win32::UI::WindowsAndMessaging::PostQuitMessage(0);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }

        let class: Vec<u16> = "TagDesktopMessageWindow\0".encode_utf16().collect();
        let instance = unsafe { GetModuleHandleW(None) }.map_err(to_io)?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            style: CS_HREDRAW | CS_VREDRAW,
            ..Default::default()
        };
        unsafe {
            RegisterClassW(&wc);
        }
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                PCWSTR(class.as_ptr()),
                PCWSTR(class.as_ptr()),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                HWND::default(),
                None,
                instance,
                None,
            )
        }
        .map_err(to_io)?;
        let name: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
        let taskbar_created = unsafe { RegisterWindowMessageW(PCWSTR(name.as_ptr())) };
        let shell_hook_name: Vec<u16> = "SHELLHOOK\0".encode_utf16().collect();
        let shell_hook = unsafe { RegisterWindowMessageW(PCWSTR(shell_hook_name.as_ptr())) };
        let shell_hook_registered = unsafe { RegisterShellHookWindow(hwnd) }.as_bool();
        Ok(Self {
            hwnd,
            taskbar_created,
            shell_hook,
            shell_hook_registered,
            shell_events: Vec::new(),
        })
    }

    pub fn wake_handle(&self) -> WakeHandle {
        WakeHandle(self.hwnd.0 as usize)
    }

    pub fn take_shell_events(&mut self) -> Vec<ShellWindowEvent> {
        std::mem::take(&mut self.shell_events)
    }

    pub fn pump(&mut self, timeout_ms: u32) -> io::Result<PumpEvent> {
        let wait = unsafe {
            MsgWaitForMultipleObjectsEx(None, timeout_ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if wait == WAIT_FAILED {
            return Err(io::Error::last_os_error());
        }

        let mut registry_changed = false;
        let mut app_event = false;
        let mut taskbar_created = false;
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE) }.as_bool() {
            if msg.message == WM_QUIT {
                return Ok(PumpEvent::Quit);
            }
            registry_changed |= msg.message == WM_REGISTRY_CHANGED;
            app_event |= msg.message == WM_APP_EVENT;
            taskbar_created |= msg.message == self.taskbar_created;
            if msg.message == self.shell_hook && self.shell_hook != 0 {
                let code = (msg.wParam.0 as u32) & 0x7FFF;
                let target_hwnd = msg.lParam.0 as usize;
                if target_hwnd != 0 {
                    match code {
                        HSHELL_WINDOWCREATED => {
                            self.shell_events
                                .push(ShellWindowEvent::Created(target_hwnd));
                        }
                        HSHELL_REDRAW => {
                            self.shell_events
                                .push(ShellWindowEvent::TitleChanged(target_hwnd));
                        }
                        HSHELL_WINDOWDESTROYED => {
                            self.shell_events
                                .push(ShellWindowEvent::Destroyed(target_hwnd));
                        }
                        _ => {}
                    }
                }
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        Ok(if taskbar_created {
            PumpEvent::TaskbarCreated
        } else if registry_changed {
            PumpEvent::RegistryChanged
        } else if app_event {
            PumpEvent::AppEvent
        } else if wait == WAIT_TIMEOUT {
            PumpEvent::Timeout
        } else {
            PumpEvent::Messages
        })
    }
}

fn to_io(error: windows::core::Error) -> io::Error {
    io::Error::other(error.to_string())
}
