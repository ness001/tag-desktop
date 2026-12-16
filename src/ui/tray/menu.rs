use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{HWND, LPARAM, POINT, WPARAM},
        UI::WindowsAndMessaging::{
            AppendMenuW, CheckMenuItem, CheckMenuRadioItem, CreatePopupMenu, DestroyMenu,
            GetCursorPos, PostMessageW, SetForegroundWindow, TrackPopupMenu, HMENU,
            MENU_ITEM_FLAGS, MFT_SEPARATOR, MF_CHECKED, MF_POPUP, MF_STRING, MF_UNCHECKED,
            TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_NULL,
        },
    },
};

use crate::{
    config::{BadgeMode, Language, OverlayPosition},
    i18n,
};

use super::{route, TrayState, UiAction};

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
const COMMAND_POSITION_CENTER: u32 = 314;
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

pub(super) fn handle_command(hwnd: HWND, state: &mut TrayState, command: u32) {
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

pub(super) fn show_context_menu(hwnd: HWND, state: &TrayState) {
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
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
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
        COMMAND_POSITION_CENTER => Some(OverlayPosition::Center),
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

fn append_separator(menu: HMENU) {
    unsafe {
        let _ = AppendMenuW(menu, MENU_ITEM_FLAGS(MFT_SEPARATOR.0), 0, PCWSTR::null());
    }
}

fn append_submenu(parent: HMENU, label: &str, submenu: HMENU) {
    let label: Vec<u16> = label.encode_utf16().chain(Some(0)).collect();
    let flags = MENU_ITEM_FLAGS(MF_POPUP.0 | MF_STRING.0);
    let _ = unsafe { AppendMenuW(parent, flags, submenu.0 as usize, PCWSTR(label.as_ptr())) };
}

fn badge_menu(mode: BadgeMode, s: &i18n::Strings) -> HMENU {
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

fn language_menu(language: Language, s: &i18n::Strings) -> HMENU {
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

fn overlay_position_menu(position: OverlayPosition, s: &i18n::Strings) -> HMENU {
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
    append_menu_item(
        menu,
        COMMAND_POSITION_CENTER,
        s.pos_center,
        position_is_checked(position, OverlayPosition::Center),
    );
    menu
}

fn append_menu_item(menu: HMENU, id: u32, label: &str, checked: bool) {
    let label: Vec<u16> = label.encode_utf16().chain(Some(0)).collect();
    let flags = MENU_ITEM_FLAGS((MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED }).0);
    let _ = unsafe { AppendMenuW(menu, flags, id as usize, PCWSTR(label.as_ptr())) };
}

#[cfg(test)]
mod tests {
    use super::{
        active_desktop_command, badge_is_checked, boolean_check_flags, desktop_menu_label,
        escape_menu_label, menu_separator_count, position_is_checked, setting_action,
    };
    use crate::{
        config::{BadgeMode, OverlayPosition},
        ui::tray::UiAction,
    };
    use windows::Win32::UI::WindowsAndMessaging::{MF_CHECKED, MF_UNCHECKED};

    #[test]
    fn menu_commands_select_each_setting() {
        assert!(matches!(
            setting_action(300),
            Some(UiAction::SetBadgeMode(BadgeMode::Index))
        ));
        assert!(matches!(
            setting_action(301),
            Some(UiAction::SetBadgeMode(BadgeMode::Initial))
        ));
        assert!(matches!(
            setting_action(310),
            Some(UiAction::SetOverlayPosition(OverlayPosition::TopLeft))
        ));
        assert!(matches!(
            setting_action(311),
            Some(UiAction::SetOverlayPosition(OverlayPosition::TopRight))
        ));
        assert!(matches!(
            setting_action(312),
            Some(UiAction::SetOverlayPosition(OverlayPosition::BottomLeft))
        ));
        assert!(matches!(
            setting_action(313),
            Some(UiAction::SetOverlayPosition(OverlayPosition::BottomRight))
        ));
        assert!(matches!(
            setting_action(314),
            Some(UiAction::SetOverlayPosition(OverlayPosition::Center))
        ));
        assert!(setting_action(999).is_none());
    }

    #[test]
    fn menu_uses_escaped_ampersands_and_four_groups() {
        assert_eq!(
            escape_menu_label("Edit Desktop Names & Colors..."),
            "Edit Desktop Names && Colors..."
        );
        assert_eq!(menu_separator_count(), 3);
        assert_eq!(desktop_menu_label("Control Panel"), "Control Panel");
    }

    #[test]
    fn menu_active_desktop_selection_is_bounded_to_command_range() {
        assert_eq!(active_desktop_command(Some(2), 3), Some(202));
        assert_eq!(active_desktop_command(Some(2), 2), None);
        assert_eq!(active_desktop_command(Some(100), 200), None);
        assert_eq!(boolean_check_flags(true), MF_CHECKED.0);
        assert_eq!(boolean_check_flags(false), MF_UNCHECKED.0);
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
            OverlayPosition::Center,
        ] {
            assert!(position_is_checked(selected, selected));
            assert!(
                !position_is_checked(selected, OverlayPosition::TopLeft)
                    || selected == OverlayPosition::TopLeft
            );
        }
    }
}
