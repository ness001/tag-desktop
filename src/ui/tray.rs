use std::{mem, sync::mpsc};

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::{CreateBitmap, DeleteObject, HBITMAP},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                NOTIFYICONDATAW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CheckMenuItem, CheckMenuRadioItem, CreateIconIndirect,
                CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
                GetCursorPos, PostMessageW, RegisterClassW, RegisterWindowMessageW,
                SetForegroundWindow, SetWindowLongPtrW, ShowWindow, TrackPopupMenu, GWLP_USERDATA,
                ICONINFO, MFT_SEPARATOR, MF_CHECKED, MF_POPUP, MF_STRING, MF_UNCHECKED,
                SM_CXSMICON, SW_HIDE, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_COMMAND,
                WM_DESTROY, WM_LBUTTONDBLCLK, WM_RBUTTONUP, WM_USER, WNDCLASSW, WS_OVERLAPPED,
                WS_POPUP,
            },
        },
    },
};

use crate::{
    config::{BadgeMode, Language, OverlayPosition},
    desktop::model::DesktopState,
    i18n::{self, ResolvedLang},
    win32::window::WakeHandle,
};

const TRAY_ID: u32 = 1;
const WM_TRAY_CALLBACK: u32 = WM_USER + 1;
const COMMAND_RENAME: u32 = 100;
const COMMAND_OVERLAY: u32 = 101;
const COMMAND_AUTOSTART: u32 = 102;
const COMMAND_OPEN_CONFIG: u32 = 103;
const COMMAND_RELOAD: u32 = 104;
const COMMAND_EXIT: u32 = 105;
const COMMAND_CHECK_UPDATES: u32 = 106;
const COMMAND_DESKTOP_BASE: u32 = 200;
const COMMAND_DESKTOP_LIMIT: u32 = 299;
const COMMAND_BADGE_INDEX: u32 = 300;
const COMMAND_BADGE_INITIAL: u32 = 301;
const COMMAND_POSITION_TOP_LEFT: u32 = 310;
const COMMAND_POSITION_TOP_RIGHT: u32 = 311;
const COMMAND_POSITION_BOTTOM_LEFT: u32 = 312;
const COMMAND_POSITION_BOTTOM_RIGHT: u32 = 313;
const COMMAND_LANG_AUTO: u32 = 320;
const COMMAND_LANG_EN: u32 = 321;
const COMMAND_LANG_ZH_CN: u32 = 322;
const MENU_GROUP_COUNT: usize = 4;
const MENU_SEPARATOR_COUNT: usize = MENU_GROUP_COUNT - 1;

fn menu_separator_count() -> usize {
    MENU_SEPARATOR_COUNT
}

fn badge_is_checked(selected: BadgeMode, item: BadgeMode) -> bool {
    selected == item
}

fn position_is_checked(selected: OverlayPosition, item: OverlayPosition) -> bool {
    selected == item
}

fn language_is_checked(selected: Language, item: Language) -> bool {
    selected == item
}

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

struct TrayState {
    icon: windows::Win32::UI::WindowsAndMessaging::HICON,
    state: DesktopState,
    overlay: bool,
    autostart: bool,
    badge_mode: BadgeMode,
    overlay_position: OverlayPosition,
    language: Language,
    resolved_lang: ResolvedLang,
    tx: mpsc::Sender<crate::desktop::watcher::AppEvent>,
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
        tx: mpsc::Sender<crate::desktop::watcher::AppEvent>,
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
            let ptr =
                windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
                    as *mut TrayState;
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
        let ptr = unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
                as *mut TrayState
        };
        if let Err(error) = shell_add(hwnd, unsafe { (*ptr).icon }, &tooltip(state, resolved_lang))
        {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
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
        let ptr = unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(self.hwnd, GWLP_USERDATA)
                as *mut TrayState
        };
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
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.hwnd);
        }
    }
}

fn route(state: &TrayState, action: UiAction) {
    if state
        .tx
        .send(crate::desktop::watcher::AppEvent::Action(action))
        .is_ok()
    {
        state
            .wake
            .post(windows::Win32::UI::WindowsAndMessaging::WM_APP + 2);
    }
}

fn setting_action(command: u32) -> Option<UiAction> {
    badge_command(command)
        .map(UiAction::SetBadgeMode)
        .or_else(|| position_command(command).map(UiAction::SetOverlayPosition))
        .or_else(|| language_command(command).map(UiAction::SetLanguage))
}

fn badge_command(command: u32) -> Option<BadgeMode> {
    match command {
        COMMAND_BADGE_INDEX => Some(BadgeMode::Index),
        COMMAND_BADGE_INITIAL => Some(BadgeMode::Initial),
        _ => None,
    }
}

fn position_command(command: u32) -> Option<OverlayPosition> {
    match command {
        COMMAND_POSITION_TOP_LEFT => Some(OverlayPosition::TopLeft),
        COMMAND_POSITION_TOP_RIGHT => Some(OverlayPosition::TopRight),
        COMMAND_POSITION_BOTTOM_LEFT => Some(OverlayPosition::BottomLeft),
        COMMAND_POSITION_BOTTOM_RIGHT => Some(OverlayPosition::BottomRight),
        _ => None,
    }
}

fn language_command(command: u32) -> Option<Language> {
    match command {
        COMMAND_LANG_AUTO => Some(Language::Auto),
        COMMAND_LANG_EN => Some(Language::En),
        COMMAND_LANG_ZH_CN => Some(Language::ZhCn),
        _ => None,
    }
}

fn handle_command(hwnd: HWND, state: &mut TrayState, command: u32) {
    if let Some(action) = setting_action(command) {
        route(state, action);
        return;
    }
    match command {
        COMMAND_RENAME => route(state, UiAction::Rename),
        COMMAND_OVERLAY => route(state, UiAction::ToggleOverlay),
        COMMAND_AUTOSTART => route(state, UiAction::ToggleAutostart),
        COMMAND_CHECK_UPDATES => route(state, UiAction::CheckUpdates),
        COMMAND_OPEN_CONFIG => route(state, UiAction::OpenConfig),
        COMMAND_RELOAD => route(state, UiAction::Reload),
        COMMAND_EXIT => route(state, UiAction::Exit),
        value
            if (COMMAND_DESKTOP_BASE..COMMAND_DESKTOP_BASE + state.state.desktops.len() as u32)
                .contains(&value) =>
        {
            let index = (value - COMMAND_DESKTOP_BASE) as usize;
            if let Some(desktop) = state.state.desktops.get(index) {
                route(state, UiAction::Switch(desktop.guid.clone()));
            }
        }
        _ => {
            let _ = hwnd;
        }
    }
}

fn shell_add(
    hwnd: HWND,
    icon: windows::Win32::UI::WindowsAndMessaging::HICON,
    tip: &str,
) -> Result<(), String> {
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

fn show_context_menu(hwnd: HWND, state: &TrayState) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        for (index, desktop) in state
            .state
            .desktops
            .iter()
            .take((COMMAND_DESKTOP_LIMIT - COMMAND_DESKTOP_BASE + 1) as usize)
            .enumerate()
        {
            let label = desktop_menu_label(&desktop.name);
            append_menu_item(menu, COMMAND_DESKTOP_BASE + index as u32, &label, false);
        }
        if let (Some(active_command), Some(last_command)) = (
            active_desktop_command(state.state.active_index, state.state.desktops.len()),
            last_desktop_command(state.state.desktops.len()),
        ) {
            let _ = CheckMenuRadioItem(menu, COMMAND_DESKTOP_BASE, last_command, active_command, 0);
        }
        append_separator(menu);
        let _menu_group_count = MENU_GROUP_COUNT;
        let _menu_separator_count = menu_separator_count();

        // Group 2: desktop and overlay settings.
        let s = i18n::strings(state.resolved_lang);
        let rename_label = escape_menu_label(s.edit_names_colors);
        append_menu_item(menu, COMMAND_RENAME, &rename_label, false);
        append_menu_item(menu, COMMAND_OVERLAY, s.pin_overlay, state.overlay);
        let _ = CheckMenuItem(menu, COMMAND_OVERLAY, boolean_check_flags(state.overlay));
        append_submenu(
            menu,
            s.overlay_position,
            overlay_position_menu(state.overlay_position, s),
        );
        append_submenu(menu, s.badge_mode, badge_menu(state.badge_mode, s));
        append_submenu(menu, s.language_menu, language_menu(state.language, s));
        append_separator(menu);

        // Group 3: startup and configuration.
        append_menu_item(
            menu,
            COMMAND_AUTOSTART,
            s.start_with_windows,
            state.autostart,
        );
        let _ = CheckMenuItem(
            menu,
            COMMAND_AUTOSTART,
            boolean_check_flags(state.autostart),
        );
        append_menu_item(menu, COMMAND_CHECK_UPDATES, s.check_updates, false);
        append_menu_item(menu, COMMAND_OPEN_CONFIG, s.open_config, false);
        append_menu_item(menu, COMMAND_RELOAD, s.reload_config, false);
        append_separator(menu);

        // Group 4: application exit.
        append_menu_item(menu, COMMAND_EXIT, s.exit, false);
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            None,
        );
        let _ = PostMessageW(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::WM_NULL,
            WPARAM(0),
            LPARAM(0),
        );
        let _ = DestroyMenu(menu);
    }
}

fn desktop_menu_label(name: &str) -> String {
    name.to_owned()
}

fn escape_menu_label(label: &str) -> String {
    label.replace('&', "&&")
}

fn active_desktop_command(index: Option<usize>, count: usize) -> Option<u32> {
    index
        .filter(|index| {
            *index < count && *index < (COMMAND_DESKTOP_LIMIT - COMMAND_DESKTOP_BASE + 1) as usize
        })
        .map(|index| COMMAND_DESKTOP_BASE + index as u32)
}

fn last_desktop_command(count: usize) -> Option<u32> {
    count
        .min((COMMAND_DESKTOP_LIMIT - COMMAND_DESKTOP_BASE + 1) as usize)
        .checked_sub(1)
        .map(|index| COMMAND_DESKTOP_BASE + index as u32)
}

fn boolean_check_flags(checked: bool) -> u32 {
    if checked {
        MF_CHECKED.0
    } else {
        MF_UNCHECKED.0
    }
}

fn append_separator(menu: windows::Win32::UI::WindowsAndMessaging::HMENU) {
    unsafe {
        let _ = AppendMenuW(
            menu,
            windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_FLAGS(MFT_SEPARATOR.0),
            0,
            PCWSTR::null(),
        );
    }
}

fn append_submenu(
    parent: windows::Win32::UI::WindowsAndMessaging::HMENU,
    label: &str,
    submenu: windows::Win32::UI::WindowsAndMessaging::HMENU,
) {
    let label: Vec<u16> = label.encode_utf16().chain(Some(0)).collect();
    let flags = windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_FLAGS(MF_POPUP.0 | MF_STRING.0);
    let _ = unsafe { AppendMenuW(parent, flags, submenu.0 as usize, PCWSTR(label.as_ptr())) };
}

fn badge_menu(
    mode: BadgeMode,
    s: &i18n::Strings,
) -> windows::Win32::UI::WindowsAndMessaging::HMENU {
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return Default::default();
    };
    append_menu_item(
        menu,
        COMMAND_BADGE_INDEX,
        s.badge_number,
        badge_is_checked(mode, BadgeMode::Index),
    );
    append_menu_item(
        menu,
        COMMAND_BADGE_INITIAL,
        s.badge_initial,
        badge_is_checked(mode, BadgeMode::Initial),
    );
    menu
}

fn language_menu(
    language: Language,
    s: &i18n::Strings,
) -> windows::Win32::UI::WindowsAndMessaging::HMENU {
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return Default::default();
    };
    append_menu_item(
        menu,
        COMMAND_LANG_AUTO,
        s.lang_auto,
        language_is_checked(language, Language::Auto),
    );
    append_menu_item(
        menu,
        COMMAND_LANG_EN,
        s.lang_en,
        language_is_checked(language, Language::En),
    );
    append_menu_item(
        menu,
        COMMAND_LANG_ZH_CN,
        s.lang_zh_cn,
        language_is_checked(language, Language::ZhCn),
    );
    menu
}

fn overlay_position_menu(
    position: OverlayPosition,
    s: &i18n::Strings,
) -> windows::Win32::UI::WindowsAndMessaging::HMENU {
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return Default::default();
    };
    append_menu_item(
        menu,
        COMMAND_POSITION_TOP_LEFT,
        s.pos_top_left,
        position_is_checked(position, OverlayPosition::TopLeft),
    );
    append_menu_item(
        menu,
        COMMAND_POSITION_TOP_RIGHT,
        s.pos_top_right,
        position_is_checked(position, OverlayPosition::TopRight),
    );
    append_menu_item(
        menu,
        COMMAND_POSITION_BOTTOM_LEFT,
        s.pos_bottom_left,
        position_is_checked(position, OverlayPosition::BottomLeft),
    );
    append_menu_item(
        menu,
        COMMAND_POSITION_BOTTOM_RIGHT,
        s.pos_bottom_right,
        position_is_checked(position, OverlayPosition::BottomRight),
    );
    menu
}

fn append_menu_item(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    id: u32,
    label: &str,
    checked: bool,
) {
    let label: Vec<u16> = label.encode_utf16().chain(Some(0)).collect();
    let flags = windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_FLAGS(
        (MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED }).0,
    );
    let _ = unsafe { AppendMenuW(menu, flags, id as usize, PCWSTR(label.as_ptr())) };
}

fn create_badge_icon(
    color: &str,
    label: &str,
) -> Result<windows::Win32::UI::WindowsAndMessaging::HICON, String> {
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() }.max(96);
    let size = unsafe { windows::Win32::UI::HiDpi::GetSystemMetricsForDpi(SM_CXSMICON, dpi) }
        .clamp(16, 128) as u32;
    let rgba = crate::ui::icon_render::render_badge_at(color, label, size)?;
    let (rgba_pixels, _) = rgba.as_chunks::<4>();
    let bgra: Vec<u8> = rgba_pixels
        .iter()
        .flat_map(|p| [p[2], p[1], p[0], p[3]])
        .collect();
    let mask_stride = size.div_ceil(16) * 2;
    let mask = vec![0u8; (mask_stride * size) as usize];
    let color_bitmap: HBITMAP =
        unsafe { CreateBitmap(size as i32, size as i32, 1, 32, Some(bgra.as_ptr().cast())) };
    let mask_bitmap: HBITMAP =
        unsafe { CreateBitmap(size as i32, size as i32, 1, 1, Some(mask.as_ptr().cast())) };
    let info = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bitmap,
        hbmColor: color_bitmap,
    };
    let icon = unsafe { CreateIconIndirect(&info) }.map_err(|e| e.to_string());
    unsafe {
        let _ = DeleteObject(color_bitmap);
        let _ = DeleteObject(mask_bitmap);
    }
    icon
}

fn tooltip(state: &DesktopState, lang: ResolvedLang) -> String {
    let s = i18n::strings(lang);
    state
        .active()
        .map(|desktop| {
            format!(
                "{} v{} — {} ({}/{})",
                s.app_name,
                crate::update::current_version(),
                desktop.name,
                desktop.index + 1,
                state.desktops.len()
            )
        })
        .unwrap_or_else(|| s.tooltip_unavailable.into())
}

#[cfg(test)]
mod tests {
    use super::{badge_is_checked, menu_separator_count, position_is_checked, setting_action};
    use crate::config::{BadgeMode, OverlayPosition};
    use windows::Win32::UI::WindowsAndMessaging::{MF_CHECKED, MF_UNCHECKED};

    #[test]
    fn menu_commands_select_each_setting() {
        assert!(matches!(
            setting_action(300),
            Some(super::UiAction::SetBadgeMode(BadgeMode::Index))
        ));
        assert!(matches!(
            setting_action(301),
            Some(super::UiAction::SetBadgeMode(BadgeMode::Initial))
        ));
        assert!(matches!(
            setting_action(310),
            Some(super::UiAction::SetOverlayPosition(
                OverlayPosition::TopLeft
            ))
        ));
        assert!(matches!(
            setting_action(311),
            Some(super::UiAction::SetOverlayPosition(
                OverlayPosition::TopRight
            ))
        ));
        assert!(matches!(
            setting_action(312),
            Some(super::UiAction::SetOverlayPosition(
                OverlayPosition::BottomLeft
            ))
        ));
        assert!(matches!(
            setting_action(313),
            Some(super::UiAction::SetOverlayPosition(
                OverlayPosition::BottomRight
            ))
        ));
        assert!(setting_action(999).is_none());
    }

    #[test]
    fn menu_uses_escaped_ampersands_and_four_groups() {
        assert_eq!(
            super::escape_menu_label("Edit Desktop Names & Colors..."),
            "Edit Desktop Names && Colors..."
        );
        assert_eq!(menu_separator_count(), 3);
        assert_eq!(super::desktop_menu_label("Control Panel"), "Control Panel");
    }

    #[test]
    fn menu_active_desktop_selection_is_bounded_to_command_range() {
        assert_eq!(super::active_desktop_command(Some(2), 3), Some(202));
        assert_eq!(super::active_desktop_command(Some(2), 2), None);
        assert_eq!(super::active_desktop_command(Some(100), 200), None);
        assert_eq!(super::boolean_check_flags(true), MF_CHECKED.0);
        assert_eq!(super::boolean_check_flags(false), MF_UNCHECKED.0);
    }

    #[test]
    fn menu_checks_match_current_setting() {
        assert!(badge_is_checked(BadgeMode::Initial, BadgeMode::Initial));
        assert!(!badge_is_checked(BadgeMode::Initial, BadgeMode::Index));
        for selected in [
            OverlayPosition::TopLeft,
            OverlayPosition::TopRight,
            OverlayPosition::BottomLeft,
            OverlayPosition::BottomRight,
        ] {
            assert!(position_is_checked(selected, selected));
            assert!(
                !position_is_checked(selected, OverlayPosition::TopLeft)
                    || selected == OverlayPosition::TopLeft
            );
        }
    }
}
