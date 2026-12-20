use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{HWND, LPARAM, POINT, WPARAM},
        UI::WindowsAndMessaging::{
            AppendMenuW, CheckMenuRadioItem, CreatePopupMenu, DestroyMenu, GetCursorPos,
            PostMessageW, SetForegroundWindow, TrackPopupMenu, HMENU, MENU_ITEM_FLAGS,
            MFT_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_NULL,
        },
    },
};

use crate::i18n;

use super::{route, TrayState, UiAction};

const COMMAND_SETTINGS: u32 = 100;
const COMMAND_EXIT: u32 = 105;
const COMMAND_SAVE_LAYOUT: u32 = 107;
const COMMAND_RESTORE_LAYOUT: u32 = 108;
const COMMAND_CHECK_UPDATES: u32 = 109;
const COMMAND_OPEN_CONFIG: u32 = 110;
const COMMAND_RELOAD_CONFIG: u32 = 111;
const COMMAND_DESKTOP_BASE: u32 = 200;
const COMMAND_DESKTOP_LIMIT: u32 = 299;
const MENU_GROUP_COUNT: usize = 4;
const MENU_SEPARATOR_COUNT: usize = MENU_GROUP_COUNT - 1;

pub(super) fn handle_command(hwnd: HWND, state: &mut TrayState, command: u32) {
    match command {
        COMMAND_SETTINGS => {
            if !crate::win32::dialog::focus_if_open() {
                route(state, UiAction::OpenSettings);
            }
        }
        COMMAND_CHECK_UPDATES => route(state, UiAction::CheckUpdates),
        COMMAND_OPEN_CONFIG => route(state, UiAction::OpenConfig),
        COMMAND_RELOAD_CONFIG => route(state, UiAction::ReloadConfig),
        COMMAND_SAVE_LAYOUT => route(state, UiAction::SaveLayout),
        COMMAND_RESTORE_LAYOUT => route(state, UiAction::RestoreLayout),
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

        // Group 1: switch desktops.
        for (index, desktop) in state
            .state
            .desktops
            .iter()
            .take((COMMAND_DESKTOP_LIMIT - COMMAND_DESKTOP_BASE + 1) as usize)
            .enumerate()
        {
            let label = escape_menu_label(&desktop.name);
            append_menu_item(menu, COMMAND_DESKTOP_BASE + index as u32, &label);
        }
        if let (Some(active_command), Some(last_command)) = (
            active_desktop_command(state.state.active_index, state.state.desktops.len()),
            last_desktop_command(state.state.desktops.len()),
        ) {
            let _ = CheckMenuRadioItem(menu, COMMAND_DESKTOP_BASE, last_command, active_command, 0);
        }
        append_separator(menu);
        let _menu_separator_count = MENU_SEPARATOR_COUNT;

        // Group 2: manual layout save & restore.
        let s = i18n::strings(state.resolved_lang);
        append_menu_item(menu, COMMAND_SAVE_LAYOUT, s.save_layout);
        append_menu_item(menu, COMMAND_RESTORE_LAYOUT, s.restore_layout);
        append_separator(menu);

        // Group 3: settings and utilities.
        append_menu_item(menu, COMMAND_SETTINGS, s.open_settings);
        append_menu_item(menu, COMMAND_CHECK_UPDATES, s.check_updates);
        append_menu_item(menu, COMMAND_OPEN_CONFIG, s.open_config);
        append_menu_item(menu, COMMAND_RELOAD_CONFIG, s.reload_config);
        append_separator(menu);

        // Group 4: exit.
        append_menu_item(menu, COMMAND_EXIT, s.exit);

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

fn append_separator(menu: HMENU) {
    unsafe {
        let _ = AppendMenuW(menu, MENU_ITEM_FLAGS(MFT_SEPARATOR.0), 0, PCWSTR::null());
    }
}

fn append_menu_item(menu: HMENU, id: u32, label: &str) {
    let label: Vec<u16> = label.encode_utf16().chain(Some(0)).collect();
    let _ = unsafe { AppendMenuW(menu, MF_STRING, id as usize, PCWSTR(label.as_ptr())) };
}

#[cfg(test)]
mod tests {
    use super::{
        active_desktop_command, escape_menu_label, last_desktop_command, MENU_SEPARATOR_COUNT,
    };

    #[test]
    fn menu_escapes_ampersands_and_keeps_compact_groups() {
        assert_eq!(escape_menu_label("R&D"), "R&&D");
        assert_eq!(MENU_SEPARATOR_COUNT, 3);
    }

    #[test]
    fn menu_active_desktop_selection_is_bounded_to_command_range() {
        assert_eq!(active_desktop_command(Some(2), 3), Some(202));
        assert_eq!(active_desktop_command(Some(2), 2), None);
        assert_eq!(active_desktop_command(Some(100), 200), None);
        assert_eq!(last_desktop_command(3), Some(202));
        assert_eq!(last_desktop_command(0), None);
    }
}
