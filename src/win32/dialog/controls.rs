use std::{io, mem};

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, RECT, WPARAM},
        Graphics::Gdi::{
            CreateFontIndirectW, CreateSolidBrush, DeleteObject, DrawFocusRect, FillRect,
            FrameRect, HFONT,
        },
        System::{
            SystemServices::{SS_CENTERIMAGE, SS_NOTIFY, SS_OWNERDRAW},
            WindowsProgramming::MulDiv,
        },
        UI::{
            Controls::{
                Dialogs::{ChooseColorW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW},
                SetScrollInfo, BST_CHECKED, BST_UNCHECKED, DRAWITEMSTRUCT, ODS_FOCUS,
            },
            HiDpi::GetDpiForSystem,
            WindowsAndMessaging::{
                CreateWindowExW, EnumChildWindows, GetClientRect, GetDlgItem, GetParent,
                GetScrollInfo, GetWindowTextLengthW, GetWindowTextW, SendMessageW, SetWindowPos,
                SetWindowTextW, SystemParametersInfoW, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX,
                BS_GROUPBOX, CBS_DROPDOWNLIST, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL,
                ES_AUTOHSCROLL, HMENU, HWND_BOTTOM, NONCLIENTMETRICSW, SB_VERT, SCROLLINFO,
                SIF_PAGE, SIF_POS, SIF_RANGE, SIF_TRACKPOS, SPI_GETNONCLIENTMETRICS,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WINDOW_STYLE, WM_SETFONT,
                WS_BORDER, WS_CHILD, WS_CLIPSIBLINGS, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
            },
        },
    },
};

use crate::config::{BadgeMode, Language, OverlayPosition};

use super::{
    layout::{
        scale, scale_point, scale_size, scroll_position, BUTTON_HEIGHT, COLOR_WIDTH, COLOR_X,
        COMBO_DROPDOWN_HEIGHT, CONTROL_HEIGHT, DESKTOPS_GROUP_Y, DISPLAY_GROUP_HEIGHT, GROUP_WIDTH,
        GROUP_X, NAME_WIDTH, NAME_X, PICKER_WIDTH, PICKER_X, ROW_HEIGHT, ROW_LABEL_WIDTH,
        ROW_LABEL_X, SWATCH_WIDTH, SWATCH_X,
    },
    DesktopEdit, DialogData, DisplayEdit, EditRow, RowControls,
};

pub(super) const GROUP_DESKTOPS_ID: i32 = 30;
pub(super) const GROUP_DISPLAY_ID: i32 = 31;
pub(super) const LABEL_BADGE_MODE_ID: i32 = 32;
pub(super) const COMBO_BADGE_MODE_ID: i32 = 33;
pub(super) const LABEL_OVERLAY_POS_ID: i32 = 34;
pub(super) const COMBO_OVERLAY_POS_ID: i32 = 35;
pub(super) const LABEL_LANGUAGE_ID: i32 = 36;
pub(super) const COMBO_LANGUAGE_ID: i32 = 37;
pub(super) const CHECK_PIN_OVERLAY_ID: i32 = 38;
pub(super) const CHECK_AUTOSTART_ID: i32 = 39;
pub(super) const LABEL_VERSION_ID: i32 = 43;

const DEFAULT_COLORREF: u32 = 0x00EB_6325;

pub(super) unsafe fn position_control(
    hwnd: HWND,
    id: i32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    dpi: u32,
) -> io::Result<()> {
    let control = GetDlgItem(hwnd, id).map_err(to_io)?;
    let (x, y) = scale_point(x, y, dpi);
    let (width, height) = scale_size(width, height, dpi);
    SetWindowPos(
        control,
        HWND::default(),
        x,
        y,
        width,
        height,
        SWP_NOZORDER | SWP_NOACTIVATE,
    )
    .map_err(to_io)
}

pub(super) fn system_message_font(target_dpi: u32) -> io::Result<HFONT> {
    let mut metrics = NONCLIENTMETRICSW {
        cbSize: mem::size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            Some((&mut metrics as *mut NONCLIENTMETRICSW).cast()),
            Default::default(),
        )
        .map_err(to_io)?;
    }
    let mut logfont = metrics.lfMessageFont;
    let dpi = unsafe { GetDpiForSystem() }.max(96);
    logfont.lfHeight = unsafe { MulDiv(logfont.lfHeight, target_dpi as i32, dpi as i32) };
    let font = unsafe { CreateFontIndirectW(&logfont) };
    if font.0.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(font)
    }
}

pub(super) unsafe fn apply_font(hwnd: HWND, font: HFONT) {
    if !font.0.is_null() {
        let _ = SendMessageW(hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
    }
}

unsafe extern "system" fn set_child_font(
    hwnd: HWND,
    lparam: LPARAM,
) -> windows::Win32::Foundation::BOOL {
    let font = HFONT(lparam.0 as *mut _);
    apply_font(hwnd, font);
    true.into()
}

pub(super) unsafe fn apply_font_to_children(hwnd: HWND, font: HFONT) {
    let _ = EnumChildWindows(hwnd, Some(set_child_font), LPARAM(font.0 as isize));
}

pub(super) unsafe fn create_row_controls(
    viewport: HWND,
    data: &mut DialogData,
    instance: HINSTANCE,
) -> io::Result<()> {
    for row in &mut data.rows {
        let label = format!("{} {}", data.strings.desktop_prefix, row.index + 1);
        let label_hwnd = create_control(
            viewport,
            instance,
            "STATIC",
            &label,
            row.ids.label,
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(SS_CENTERIMAGE.0),
        )?;
        let name_hwnd = create_control(
            viewport,
            instance,
            "EDIT",
            &row.edit.name,
            row.ids.name,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        )?;
        let color_hwnd = create_control(
            viewport,
            instance,
            "EDIT",
            &row.edit.color,
            row.ids.color,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        )?;
        let picker_hwnd = create_control(
            viewport,
            instance,
            "BUTTON",
            data.strings.dialog_pick,
            row.ids.picker,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        )?;
        let swatch_hwnd = create_control(
            viewport,
            instance,
            "STATIC",
            "",
            row.ids.swatch,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(SS_OWNERDRAW.0 | SS_NOTIFY.0),
        )?;
        row.controls = Some(RowControls {
            label: label_hwnd,
            name: name_hwnd,
            color: color_hwnd,
            picker: picker_hwnd,
            swatch: swatch_hwnd,
        });
        apply_font(swatch_hwnd, data.font);
    }
    Ok(())
}

pub(super) unsafe fn create_settings_controls(
    hwnd: HWND,
    data: &DialogData,
    instance: HINSTANCE,
) -> io::Result<()> {
    let s = data.strings;
    let group_style = WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WINDOW_STYLE(BS_GROUPBOX as u32);
    create_control(
        hwnd,
        instance,
        "BUTTON",
        s.settings_group_desktops,
        GROUP_DESKTOPS_ID,
        group_style,
    )?;
    create_control(
        hwnd,
        instance,
        "BUTTON",
        s.settings_group_display,
        GROUP_DISPLAY_ID,
        group_style,
    )?;

    let label_style = WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WINDOW_STYLE(SS_CENTERIMAGE.0);
    let combo_style = WS_CHILD
        | WS_VISIBLE
        | WS_TABSTOP
        | WS_VSCROLL
        | WS_CLIPSIBLINGS
        | WINDOW_STYLE(CBS_DROPDOWNLIST as u32);
    let check_style =
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_CLIPSIBLINGS | WINDOW_STYLE(BS_AUTOCHECKBOX as u32);

    create_control(
        hwnd,
        instance,
        "STATIC",
        s.badge_mode,
        LABEL_BADGE_MODE_ID,
        label_style,
    )?;
    let badge_combo = create_control(
        hwnd,
        instance,
        "COMBOBOX",
        "",
        COMBO_BADGE_MODE_ID,
        combo_style,
    )?;
    populate_combo(
        badge_combo,
        &[s.badge_number, s.badge_initial],
        match data.display.badge_mode {
            BadgeMode::Index => 0,
            BadgeMode::Initial => 1,
        },
    );

    create_control(
        hwnd,
        instance,
        "STATIC",
        s.overlay_position,
        LABEL_OVERLAY_POS_ID,
        label_style,
    )?;
    let pos_combo = create_control(
        hwnd,
        instance,
        "COMBOBOX",
        "",
        COMBO_OVERLAY_POS_ID,
        combo_style,
    )?;
    populate_combo(
        pos_combo,
        &[
            s.pos_top_left,
            s.pos_top_right,
            s.pos_bottom_left,
            s.pos_bottom_right,
            s.pos_center,
        ],
        match data.display.overlay_position {
            OverlayPosition::TopLeft => 0,
            OverlayPosition::TopRight => 1,
            OverlayPosition::BottomLeft => 2,
            OverlayPosition::BottomRight => 3,
            OverlayPosition::Center => 4,
        },
    );

    create_control(
        hwnd,
        instance,
        "STATIC",
        s.language_menu,
        LABEL_LANGUAGE_ID,
        label_style,
    )?;
    let lang_combo = create_control(
        hwnd,
        instance,
        "COMBOBOX",
        "",
        COMBO_LANGUAGE_ID,
        combo_style,
    )?;
    populate_combo(
        lang_combo,
        &[s.lang_auto, s.lang_en, s.lang_zh_cn],
        match data.display.language {
            Language::Auto => 0,
            Language::En => 1,
            Language::ZhCn => 2,
        },
    );

    let pin_check = create_control(
        hwnd,
        instance,
        "BUTTON",
        s.pin_overlay,
        CHECK_PIN_OVERLAY_ID,
        check_style,
    )?;
    set_checked(pin_check, data.display.keep_overlay);

    let autostart_check = create_control(
        hwnd,
        instance,
        "BUTTON",
        s.start_with_windows,
        CHECK_AUTOSTART_ID,
        check_style,
    )?;
    set_checked(autostart_check, data.display.start_with_windows);

    let version_text = format!("{} v{}", s.app_name, crate::update::current_version());
    create_control(
        hwnd,
        instance,
        "STATIC",
        &version_text,
        LABEL_VERSION_ID,
        label_style,
    )?;
    Ok(())
}

pub(super) unsafe fn position_settings_controls(hwnd: HWND, data: &DialogData) -> io::Result<()> {
    let dpi = data.dpi;
    let layout = data.layout;
    position_control(
        hwnd,
        GROUP_DESKTOPS_ID,
        GROUP_X,
        DESKTOPS_GROUP_Y,
        GROUP_WIDTH,
        layout.desktops_group_height(),
        dpi,
    )?;

    let dy = layout.display_group_y();
    position_control(
        hwnd,
        GROUP_DISPLAY_ID,
        GROUP_X,
        dy,
        GROUP_WIDTH,
        DISPLAY_GROUP_HEIGHT,
        dpi,
    )?;
    position_control(hwnd, LABEL_BADGE_MODE_ID, 24, dy + 22, 86, 22, dpi)?;
    position_control(
        hwnd,
        COMBO_BADGE_MODE_ID,
        114,
        dy + 20,
        114,
        COMBO_DROPDOWN_HEIGHT,
        dpi,
    )?;
    position_control(hwnd, LABEL_OVERLAY_POS_ID, 240, dy + 22, 96, 22, dpi)?;
    position_control(
        hwnd,
        COMBO_OVERLAY_POS_ID,
        340,
        dy + 20,
        104,
        COMBO_DROPDOWN_HEIGHT,
        dpi,
    )?;

    position_control(hwnd, LABEL_LANGUAGE_ID, 24, dy + 52, 86, 22, dpi)?;
    position_control(
        hwnd,
        COMBO_LANGUAGE_ID,
        114,
        dy + 50,
        114,
        COMBO_DROPDOWN_HEIGHT,
        dpi,
    )?;
    position_control(hwnd, CHECK_PIN_OVERLAY_ID, 240, dy + 52, 204, 22, dpi)?;
    position_control(hwnd, CHECK_AUTOSTART_ID, 24, dy + 82, 204, 22, dpi)?;

    position_control(
        hwnd,
        LABEL_VERSION_ID,
        14,
        layout.footer_row_y(),
        250,
        BUTTON_HEIGHT,
        dpi,
    )?;

    // Keep group boxes behind all sibling controls so they never paint over them.
    for group_id in [GROUP_DESKTOPS_ID, GROUP_DISPLAY_ID] {
        if let Ok(group) = GetDlgItem(hwnd, group_id) {
            let _ = SetWindowPos(
                group,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
    Ok(())
}

pub(super) unsafe fn collect_display_edit(hwnd: HWND) -> DisplayEdit {
    let badge_mode = match combo_selection(hwnd, COMBO_BADGE_MODE_ID) {
        1 => BadgeMode::Initial,
        _ => BadgeMode::Index,
    };
    let overlay_position = match combo_selection(hwnd, COMBO_OVERLAY_POS_ID) {
        0 => OverlayPosition::TopLeft,
        1 => OverlayPosition::TopRight,
        2 => OverlayPosition::BottomLeft,
        3 => OverlayPosition::BottomRight,
        _ => OverlayPosition::Center,
    };
    let language = match combo_selection(hwnd, COMBO_LANGUAGE_ID) {
        1 => Language::En,
        2 => Language::ZhCn,
        _ => Language::Auto,
    };
    DisplayEdit {
        badge_mode,
        keep_overlay: is_checked(hwnd, CHECK_PIN_OVERLAY_ID),
        overlay_position,
        language,
        start_with_windows: is_checked(hwnd, CHECK_AUTOSTART_ID),
    }
}

unsafe fn populate_combo(combo: HWND, items: &[&str], selected: usize) {
    for item in items {
        let wide: Vec<u16> = item.encode_utf16().chain(Some(0)).collect();
        let _ = SendMessageW(
            combo,
            CB_ADDSTRING,
            WPARAM(0),
            LPARAM(wide.as_ptr() as isize),
        );
    }
    let _ = SendMessageW(combo, CB_SETCURSEL, WPARAM(selected), LPARAM(0));
}

unsafe fn combo_selection(hwnd: HWND, id: i32) -> isize {
    let Ok(control) = GetDlgItem(hwnd, id) else {
        return -1;
    };
    SendMessageW(control, CB_GETCURSEL, WPARAM(0), LPARAM(0)).0
}

unsafe fn set_checked(checkbox: HWND, checked: bool) {
    let state = if checked {
        BST_CHECKED.0 as usize
    } else {
        BST_UNCHECKED.0 as usize
    };
    let _ = SendMessageW(checkbox, BM_SETCHECK, WPARAM(state), LPARAM(0));
}

unsafe fn is_checked(hwnd: HWND, id: i32) -> bool {
    let Ok(control) = GetDlgItem(hwnd, id) else {
        return false;
    };
    SendMessageW(control, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 as u32 == BST_CHECKED.0
}

unsafe fn create_control(
    parent: HWND,
    instance: HINSTANCE,
    class_name: &str,
    title: &str,
    id: i32,
    style: WINDOW_STYLE,
) -> io::Result<HWND> {
    let class: Vec<u16> = class_name.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    CreateWindowExW(
        Default::default(),
        PCWSTR(class.as_ptr()),
        PCWSTR(title.as_ptr()),
        style,
        0,
        0,
        0,
        0,
        parent,
        HMENU(id as usize as *mut _),
        instance,
        None,
    )
    .map_err(to_io)
}

pub(super) fn picker_color_id(rows: &[EditRow], picker_id: i32) -> Option<i32> {
    rows.iter()
        .find(|row| row.ids.picker == picker_id || row.ids.swatch == picker_id)
        .map(|row| row.ids.color)
}

pub(super) unsafe fn scroll_by_command(hwnd: HWND, data: &mut DialogData, command: u16) {
    let mut scroll = SCROLLINFO {
        cbSize: mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_POS | SIF_TRACKPOS | SIF_PAGE,
        ..Default::default()
    };
    if GetScrollInfo(hwnd, SB_VERT, &mut scroll).is_err() {
        return;
    }
    let page = scroll.nPage as i32;
    let next = match command {
        0 => data.scroll_position - scale(ROW_HEIGHT, data.dpi),
        1 => data.scroll_position + scale(ROW_HEIGHT, data.dpi),
        2 => data.scroll_position - page,
        3 => data.scroll_position + page,
        4 | 5 => scroll.nTrackPos,
        6 => 0,
        7 => i32::MAX,
        _ => data.scroll_position,
    };
    update_scroll(hwnd, data, next);
}

pub(super) unsafe fn ensure_row_visible(hwnd: HWND, data: &mut DialogData, row: usize) {
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    let viewport_height = rect.bottom - rect.top;
    let top = scale(row as i32 * ROW_HEIGHT, data.dpi);
    let bottom = top + scale(ROW_HEIGHT, data.dpi);
    let next = if top < data.scroll_position {
        top
    } else if bottom > data.scroll_position + viewport_height {
        bottom - viewport_height
    } else {
        data.scroll_position
    };
    update_scroll(hwnd, data, next);
}

pub(super) unsafe fn update_scroll(hwnd: HWND, data: &mut DialogData, position: i32) {
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    let viewport_height = (rect.bottom - rect.top).max(1);
    let content_height = scale(
        (data.rows.len() as i32).saturating_mul(ROW_HEIGHT),
        data.dpi,
    );
    data.scroll_position = scroll_position(position, content_height, viewport_height);
    let info = SCROLLINFO {
        cbSize: mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: content_height.saturating_sub(1).max(0),
        nPage: viewport_height as u32,
        nPos: data.scroll_position,
        ..Default::default()
    };
    let _ = SetScrollInfo(hwnd, SB_VERT, &info, true);

    for (index, row) in data.rows.iter().enumerate() {
        let Some(controls) = row.controls else {
            continue;
        };
        let y = scale(index as i32 * ROW_HEIGHT, data.dpi) - data.scroll_position;
        let pos = |x, width| {
            (
                scale(x, data.dpi),
                y,
                scale(width, data.dpi),
                scale(CONTROL_HEIGHT, data.dpi),
            )
        };
        for (control, (x, cy, width, height)) in [
            (controls.label, pos(ROW_LABEL_X, ROW_LABEL_WIDTH)),
            (controls.name, pos(NAME_X, NAME_WIDTH)),
            (controls.swatch, pos(SWATCH_X, SWATCH_WIDTH)),
            (controls.color, pos(COLOR_X, COLOR_WIDTH)),
            (controls.picker, pos(PICKER_X, PICKER_WIDTH)),
        ] {
            let _ = SetWindowPos(
                control,
                HWND::default(),
                x,
                cy,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

pub(super) unsafe fn draw_swatch(data: &DialogData, item: *const DRAWITEMSTRUCT) -> bool {
    if item.is_null() {
        return false;
    }
    let item = &*item;
    let Some(row) = data
        .rows
        .iter()
        .find(|row| row.ids.swatch as u32 == item.CtlID)
    else {
        return false;
    };
    let color = if let Some(controls) = row.controls {
        let mut buffer = [0u16; 32];
        let copied = GetWindowTextW(controls.color, &mut buffer).max(0) as usize;
        let text = String::from_utf16_lossy(&buffer[..copied.min(buffer.len())]);
        colorref_from_hex(&text)
    } else {
        colorref_from_hex(&get_text(data.viewport, row.ids.color))
    };
    let brush = CreateSolidBrush(color);
    if brush.0.is_null() {
        return false;
    }
    let _ = FillRect(item.hDC, &item.rcItem, brush);
    let border = CreateSolidBrush(COLORREF(0x0080_8080));
    if !border.0.is_null() {
        let _ = FrameRect(item.hDC, &item.rcItem, border);
        let _ = DeleteObject(border);
    }
    if item.itemState.0 & ODS_FOCUS.0 != 0 {
        let _ = DrawFocusRect(item.hDC, &item.rcItem);
    }
    let _ = DeleteObject(brush);
    true
}

pub(super) unsafe fn collect_edits(
    dialog: HWND,
    data: &mut DialogData,
) -> Result<Vec<DesktopEdit>, (i32, String)> {
    let mut edits = Vec::with_capacity(data.rows.len());
    for row in &data.rows {
        let name = get_text(data.viewport, row.ids.name);
        if name.trim().is_empty() {
            return Err((
                row.ids.name,
                format!(
                    "{} {} {}",
                    data.strings.desktop_prefix,
                    row.index + 1,
                    data.strings.dialog_need_name
                ),
            ));
        }
        let color = get_text(data.viewport, row.ids.color);
        let color = crate::config::normalize_color(&color).map_err(|_| {
            (
                row.ids.color,
                format!(
                    "{} {} {}",
                    data.strings.desktop_prefix,
                    row.index + 1,
                    data.strings.dialog_bad_color
                ),
            )
        })?;
        edits.push(DesktopEdit {
            guid: row.edit.guid.clone(),
            name: name.trim().to_owned(),
            color,
        });
    }
    let _ = dialog;
    Ok(edits)
}

unsafe fn set_text(hwnd: HWND, id: i32, text: &str) {
    if let Ok(control) = GetDlgItem(hwnd, id) {
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let _ = SetWindowTextW(control, PCWSTR(wide.as_ptr()));
    }
}

unsafe fn get_text(hwnd: HWND, id: i32) -> String {
    let Ok(control) = GetDlgItem(hwnd, id) else {
        return String::new();
    };
    let length = GetWindowTextLengthW(control).max(0) as usize;
    let mut buffer = vec![0u16; length + 1];
    let copied = GetWindowTextW(control, &mut buffer).max(0) as usize;
    String::from_utf16_lossy(&buffer[..copied.min(length)])
}

pub(super) fn colorref_from_hex(value: &str) -> COLORREF {
    let default = COLORREF(DEFAULT_COLORREF);
    let Ok(normalized) = crate::config::normalize_color(value) else {
        return default;
    };
    let rgb = u32::from_str_radix(&normalized[1..], 16).unwrap_or(0x2563EB);
    COLORREF(((rgb & 0x0000FF) << 16) | (rgb & 0x00FF00) | ((rgb & 0xFF0000) >> 16))
}

pub(super) unsafe fn choose_color(hwnd: HWND, color_id: i32, custom_colors: &mut [COLORREF; 16]) {
    let color = colorref_from_hex(&get_text(hwnd, color_id));
    let owner = GetParent(hwnd).unwrap_or(hwnd);
    let mut cc = CHOOSECOLORW {
        lStructSize: mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner,
        rgbResult: color,
        lpCustColors: custom_colors.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    if ChooseColorW(&mut cc).as_bool() {
        let rgb = cc.rgbResult.0;
        let value = format!(
            "#{:02X}{:02X}{:02X}",
            rgb & 0xff,
            (rgb >> 8) & 0xff,
            (rgb >> 16) & 0xff
        );
        set_text(hwnd, color_id, &value);
    }
}

pub(super) fn to_io(error: windows::core::Error) -> io::Error {
    io::Error::other(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::colorref_from_hex;

    #[test]
    fn color_picker_initializes_from_current_hex_color() {
        assert_eq!(colorref_from_hex("#123456").0, 0x00563412);
    }

    #[test]
    fn color_picker_uses_fallback_for_invalid_hex_color() {
        assert_eq!(colorref_from_hex("invalid").0, 0x00EB6325);
    }
}
