mod icon;
mod menu;

use std::{mem, sync::mpsc};

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                NOTIFYICONDATAW,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, GetWindowLongPtrW,
                RegisterClassW, RegisterWindowMessageW, SetWindowLongPtrW, ShowWindow,
                GWLP_USERDATA, HICON, SW_HIDE, WM_APP, WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK,
                WM_RBUTTONUP, WM_USER, WNDCLASSW, WS_OVERLAPPED, WS_POPUP,
            },
        },
    },
};

use crate::{
    config::{BadgeMode, Language, OverlayPosition},
    desktop::{model::DesktopState, watcher::AppEvent},
    i18n::ResolvedLang,
    win32::window::WakeHandle,
};

use self::{
    icon::{create_badge_icon, tooltip},
    menu::{handle_command, show_context_menu},
};

const TRAY_ID: u32 = 1;
const WM_TRAY_CALLBACK: u32 = WM_USER + 1;

pub struct TraySettings {
    pub overlay: bool,
    pub autostart: bool,
    pub badge_mode: BadgeMode,
    pub overlay_position: OverlayPosition,
    pub language: Language,
    pub resolved_lang: ResolvedLang,
}

#[derive(Clone, Debug)]
pub enum UiAction {
    Rename,
    Switch(String),
    ToggleOverlay,
    ToggleAutostart,
    SetBadgeMode(BadgeMode),
    SetOverlayPosition(OverlayPosition),
    SetLanguage(Language),
    CheckUpdates,
    OpenConfig,
    Reload,
    Exit,
}

pub(super) struct TrayState {
    icon: HICON,
    pub(super) state: DesktopState,
    pub(super) overlay: bool,
    pub(super) autostart: bool,
    pub(super) badge_mode: BadgeMode,
    pub(super) overlay_position: OverlayPosition,
    pub(super) language: Language,
    pub(super) resolved_lang: ResolvedLang,
    tx: mpsc::Sender<AppEvent>,
    wake: WakeHandle,
    taskbar_created: u32,
}

pub struct Tray {
    hwnd: HWND,
}

impl Tray {
    pub fn create(
        state: &DesktopState,
        badge: &str,
        settings: TraySettings,
        tx: mpsc::Sender<AppEvent>,
        wake: WakeHandle,
    ) -> Result<Self, String> {
        let icon = create_badge_icon(
            state
                .active()
                .map(|d| d.color.as_str())
                .unwrap_or("#2563EB"),
            badge,
        )?;
        let taskbar_name: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
        let taskbar_created = unsafe { RegisterWindowMessageW(PCWSTR(taskbar_name.as_ptr())) };
        let resolved_lang = settings.resolved_lang;
        let state_data = Box::new(TrayState {
            icon,
            state: state.clone(),
            overlay: settings.overlay,
            autostart: settings.autostart,
            badge_mode: settings.badge_mode,
            overlay_position: settings.overlay_position,
            language: settings.language,
            resolved_lang,
            tx,
            wake,
            taskbar_created,
        });
        let class: Vec<u16> = "TagDesktopNativeTrayWindow\0".encode_utf16().collect();
        let instance = unsafe { GetModuleHandleW(None) }.map_err(|error| error.to_string())?;
        unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrayState;
            if ptr.is_null() {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            let state = &mut *ptr;
            if msg == state.taskbar_created {
                let _ = shell_add(
                    hwnd,
                    state.icon,
                    &tooltip(&state.state, state.resolved_lang),
                );
                return LRESULT(0);
            }
            match msg {
                WM_TRAY_CALLBACK => {
                    match lp.0 as u32 {
                        WM_RBUTTONUP => show_context_menu(hwnd, state),
                        WM_LBUTTONDBLCLK => route(state, UiAction::Rename),
                        _ => {}
                    }
                    LRESULT(0)
                }
                WM_COMMAND => {
                    handle_command(hwnd, state, (wp.0 & 0xffff) as u32);
                    LRESULT(0)
                }
                WM_DESTROY => {
                    let nid = notify_data(hwnd, "");
                    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                    let owned = Box::from_raw(ptr);
                    let _ = DestroyIcon(owned.icon);
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, msg, wp, lp),
            }
        }
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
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
                WS_OVERLAPPED | WS_POPUP,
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
        .map_err(|error| error.to_string())?;
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state_data) as isize);
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrayState };
        if let Err(error) = shell_add(hwnd, unsafe { (*ptr).icon }, &tooltip(state, resolved_lang))
        {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return Err(error);
        }
        Ok(Self { hwnd })
    }

    pub fn refresh(
        &self,
        state: &DesktopState,
        badge: &str,
        settings: TraySettings,
    ) -> Result<(), String> {
        let ptr = unsafe { GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut TrayState };
        if ptr.is_null() {
            return Err("tray window state unavailable".into());
        }
        let state_data = unsafe { &mut *ptr };
        let icon = create_badge_icon(
            state
                .active()
                .map(|desktop| desktop.color.as_str())
                .unwrap_or("#2563EB"),
            badge,
        )?;
        let tip = tooltip(state, settings.resolved_lang);
        let mut nid = notify_data(self.hwnd, &tip);
        nid.hIcon = icon;
        if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) }.as_bool() {
            let mut add = notify_data(self.hwnd, &tip);
            add.hIcon = icon;
            if !unsafe { Shell_NotifyIconW(NIM_ADD, &add) }.as_bool() {
                unsafe {
                    let _ = DestroyIcon(icon);
                }
                return Err("Shell_NotifyIconW modify and re-add failed".into());
            }
        }
        let old = std::mem::replace(&mut state_data.icon, icon);
        unsafe {
            let _ = DestroyIcon(old);
        }
        state_data.state = state.clone();
        state_data.overlay = settings.overlay;
        state_data.autostart = settings.autostart;
        state_data.badge_mode = settings.badge_mode;
        state_data.overlay_position = settings.overlay_position;
        state_data.language = settings.language;
        state_data.resolved_lang = settings.resolved_lang;
        Ok(())
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

pub(super) fn route(state: &TrayState, action: UiAction) {
    if state.tx.send(AppEvent::Action(action)).is_ok() {
        state.wake.post(WM_APP + 2);
    }
}

fn shell_add(hwnd: HWND, icon: HICON, tip: &str) -> Result<(), String> {
    let mut nid = notify_data(hwnd, tip);
    nid.hIcon = icon;
    if unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool() {
        Ok(())
    } else {
        Err("Shell_NotifyIconW(NIM_ADD) failed".into())
    }
}

fn notify_data(hwnd: HWND, tip: &str) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY_CALLBACK,
        ..Default::default()
    };
    for (dst, src) in data.szTip.iter_mut().zip(tip.encode_utf16().take(127)) {
        *dst = src;
    }
    data
}
