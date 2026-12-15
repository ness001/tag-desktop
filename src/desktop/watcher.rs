use std::{io, sync::mpsc, thread};

use crate::win32::window::{WakeHandle, WM_REGISTRY_CHANGED};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_FAILED, WAIT_OBJECT_0},
    System::{
        Registry::{RegNotifyChangeKeyValue, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME},
        Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE},
    },
};

pub enum WatchMessage {
    Changed,
    Error(String),
}

pub enum UpdateEvent {
    Available(crate::update::ReleaseInfo, bool),
    UpToDate(bool),
    Error(String, bool),
    Ready(std::path::PathBuf),
}

pub enum AppEvent {
    Watch(WatchMessage),
    Action(crate::ui::tray::UiAction),
    Update(UpdateEvent),
}
pub struct Watcher {
    stop: HANDLE,
    thread: Option<thread::JoinHandle<()>>,
}

impl Watcher {
    pub fn start(wake: WakeHandle, tx: mpsc::Sender<AppEvent>) -> io::Result<Self> {
        let stop = unsafe { CreateEventW(None, true, false, None) }.map_err(to_io)?;
        let worker_stop = stop.0 as usize;
        let thread = thread::Builder::new()
            .name("tag-desktop-registry".into())
            .spawn(move || {
                let key = match crate::win32::registry::open_watch_key() {
                    Ok(raw) => raw,
                    Err(error) => {
                        let _ = tx.send(AppEvent::Watch(WatchMessage::Error(error.to_string())));
                        return;
                    }
                };
                let changed = match unsafe { CreateEventW(None, true, false, None) } {
                    Ok(handle) => handle,
                    Err(error) => {
                        crate::win32::registry::close_raw_key(key);
                        let _ = tx.send(AppEvent::Watch(WatchMessage::Error(error.to_string())));
                        return;
                    }
                };
                loop {
                    let _ = unsafe { windows::Win32::System::Threading::ResetEvent(changed) };
                    let status = unsafe {
                        RegNotifyChangeKeyValue(
                            windows::Win32::System::Registry::HKEY(key as *mut _),
                            true,
                            REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET,
                            changed,
                            true,
                        )
                    };
                    if status.0 != 0 {
                        let _ = tx.send(AppEvent::Watch(WatchMessage::Error(format!(
                            "RegNotifyChangeKeyValue: {}",
                            status.0
                        ))));
                        break;
                    }
                    let handles = [HANDLE(worker_stop as *mut _), changed];
                    let result = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
                    if result == WAIT_OBJECT_0 {
                        break;
                    }
                    if result == WAIT_FAILED {
                        let _ = tx.send(AppEvent::Watch(WatchMessage::Error(
                            io::Error::last_os_error().to_string(),
                        )));
                        break;
                    }
                    if result.0 == WAIT_OBJECT_0.0 + 1 {
                        if tx.send(AppEvent::Watch(WatchMessage::Changed)).is_err() {
                            break;
                        } else {
                            wake.post(WM_REGISTRY_CHANGED);
                        }
                    }
                }
                unsafe {
                    let _ = CloseHandle(changed);
                }
                crate::win32::registry::close_raw_key(key);
            })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = unsafe { SetEvent(self.stop) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        unsafe {
            let _ = CloseHandle(self.stop);
        }
    }
}

fn to_io(error: windows::core::Error) -> io::Error {
    io::Error::other(error.to_string())
}
