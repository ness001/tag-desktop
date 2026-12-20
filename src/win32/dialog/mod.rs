mod controls;
mod layout;
mod template;

use std::{
    io, mem,
    sync::{
        atomic::{AtomicIsize, Ordering},
        OnceLock,
    },
};

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            DeleteObject, GetMonitorInfoW, GetSysColorBrush, InvalidateRect, MonitorFromPoint,
            COLOR_BTNFACE, HFONT, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        },
        System::{LibraryLoader::GetModuleHandleW, WindowsProgramming::MulDiv},
        UI::{
            Controls::DRAWITEMSTRUCT,
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
            Input::KeyboardAndMouse::SetFocus,
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DialogBoxIndirectParamW, EndDialog, GetCursorPos,
                GetDlgItem, GetParent, GetWindowLongPtrW, GetWindowLongW, LoadImageW, MessageBoxW,
                RegisterClassW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
                ShowWindow, DLGTEMPLATE, GWLP_USERDATA, GWL_EXSTYLE, GWL_STYLE, HMENU, ICON_BIG,
                ICON_SMALL, IDCANCEL, IDOK, IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, MB_ICONWARNING,
                MB_OK, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_RESTORE, WINDOW_EX_STYLE,
                WINDOW_STYLE, WM_COMMAND, WM_DESTROY, WM_DPICHANGED, WM_DRAWITEM, WM_INITDIALOG,
                WM_MOUSEWHEEL, WM_SETICON, WM_VSCROLL, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN,
                WS_VISIBLE, WS_VSCROLL,
            },
        },
    },
};

use crate::config::{BadgeMode, Language, OverlayPosition};

use controls::{
    apply_font, apply_font_to_children, choose_color, collect_display_edit, collect_edits,
    create_row_controls, create_settings_controls, draw_swatch, ensure_row_visible,
    picker_color_id, position_control, position_settings_controls, scroll_by_command,
    system_message_font, to_io, update_scroll,
};
use layout::{
    layout, layout_with_limit, row_ids, scale, scale_signed, scale_size, unscale, viewport_rect,
    Layout, RowIds, BUTTON_HEIGHT, BUTTON_WIDTH, COLOR_WIDTH, FOOTER_HEIGHT, HEADER_COLOR_X,
    HEADER_DESKTOP_X, HEADER_HEIGHT, HEADER_HEIGHT_CONTROL, HEADER_NAME_X, HEADER_Y,
    LAYOUT_BUTTON_CANCEL_X, LAYOUT_BUTTON_SAVE_X, MAX_ROWS, NAME_WIDTH, ROW_HEIGHT,
    ROW_LABEL_WIDTH,
};
use template::{build_template, HEADER_COLOR_ID, HEADER_DESKTOP_ID, HEADER_NAME_ID};

const VIEWPORT_ID: i32 = 10;
const VIEWPORT_CLASS: &str = "TagDesktopNamesColorsViewport";
static REGISTER_VIEWPORT: OnceLock<()> = OnceLock::new();
static ACTIVE_SETTINGS_DIALOG: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DesktopEdit {
    pub guid: String,
    pub name: String,
    pub color: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisplayEdit {
    pub badge_mode: BadgeMode,
    pub keep_overlay: bool,
    pub overlay_position: OverlayPosition,
    pub language: Language,
    pub start_with_windows: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SettingsDialogResult {
    Saved {
        desktops: Vec<DesktopEdit>,
        display: DisplayEdit,
    },
}

#[derive(Clone, Copy)]
struct RowControls {
    label: HWND,
    name: HWND,
    color: HWND,
    picker: HWND,
    swatch: HWND,
}

struct EditRow {
    edit: DesktopEdit,
    index: usize,
    ids: RowIds,
    controls: Option<RowControls>,
}

struct DialogData {
    rows: Vec<EditRow>,
    display: DisplayEdit,
    viewport: HWND,
    result: Option<SettingsDialogResult>,
    initialization_error: Option<String>,
    scroll_position: i32,
    wheel_remainder: i32,
    font: HFONT,
    dpi: u32,
    layout: Layout,
    custom_colors: [COLORREF; 16],
    strings: &'static crate::i18n::Strings,
}

pub fn focus_if_open() -> bool {
    let raw = ACTIVE_SETTINGS_DIALOG.load(Ordering::Acquire);
    if raw == 0 {
        return false;
    }
    let hwnd = HWND(raw as *mut _);
    unsafe {
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = SetForegroundWindow(hwnd);
    }
    true
}

pub fn open_settings(
    desktops: &[crate::desktop::model::DesktopInfo],
    display: DisplayEdit,
    strings: &'static crate::i18n::Strings,
) -> io::Result<Option<SettingsDialogResult>> {
    if focus_if_open() {
        return Ok(None);
    }
    if desktops.len() > MAX_ROWS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "too many virtual desktops for Win32 control IDs",
        ));
    }
    let mut rows = Vec::with_capacity(desktops.len());
    for (row, desktop) in desktops.iter().enumerate() {
        rows.push(EditRow {
            edit: DesktopEdit {
                guid: desktop.guid.clone(),
                name: desktop.name.clone(),
                color: desktop.color.clone(),
            },
            index: desktop.index,
            ids: row_ids(row)?,
            controls: None,
        });
    }

    register_viewport_class();
    let mut template = build_template(rows.len(), strings);
    let mut data = Box::new(DialogData {
        rows,
        display,
        viewport: HWND::default(),
        result: None,
        initialization_error: None,
        scroll_position: 0,
        wheel_remainder: 0,
        font: HFONT::default(),
        dpi: 96,
        layout: layout(desktops.len()),
        custom_colors: [COLORREF(0); 16],
        strings,
    });
    let result = unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(None).map_err(to_io)?,
            template.as_mut_ptr().cast::<DLGTEMPLATE>(),
            HWND::default(),
            Some(dialog_proc),
            LPARAM((&mut *data as *mut DialogData) as isize),
        )
    };
    let creation_error = (result == -1).then(io::Error::last_os_error);
    if !data.font.0.is_null() {
        unsafe {
            let _ = DeleteObject(data.font);
        }
        data.font = HFONT::default();
    }
    if let Some(message) = data.initialization_error.take() {
        return Err(io::Error::other(message));
    }
    if let Some(error) = creation_error {
        return Err(error);
    }
    Ok(data.result.take())
}

unsafe extern "system" fn dialog_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    if message == WM_INITDIALOG {
        ACTIVE_SETTINGS_DIALOG.store(hwnd.0 as isize, Ordering::Release);
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let _ = SetWindowPos(
            hwnd,
            HWND::default(),
            point.x,
            point.y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let data = &mut *(lparam.0 as *mut DialogData);
        data.dpi = GetDpiForWindow(hwnd).max(1);
        if let Err(error) = initialize_dialog(hwnd, data) {
            data.initialization_error = Some(error.to_string());
            let _ = EndDialog(hwnd, -1);
        } else {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, data as *mut DialogData as isize);
        }
        return 1;
    }
    if message == WM_DPICHANGED {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogData;
        if !ptr.is_null() && lparam.0 != 0 {
            let new_dpi = (wparam.0 as u32 & 0xffff).max(1);
            let old_dpi = (*ptr).dpi;
            (*ptr).scroll_position = MulDiv(
                (*ptr).scroll_position,
                new_dpi as i32,
                old_dpi.max(1) as i32,
            );
            (*ptr).dpi = new_dpi;
            if let Ok(font) = system_message_font(new_dpi) {
                let old_font = (*ptr).font;
                (*ptr).font = font;
                apply_font(hwnd, font);
                apply_font_to_children(hwnd, font);
                if !old_font.0.is_null() {
                    let _ = DeleteObject(old_font);
                }
            }
            let suggested = &*(lparam.0 as *const RECT);
            let point = POINT {
                x: suggested.left + (suggested.right - suggested.left) / 2,
                y: suggested.top + (suggested.bottom - suggested.top) / 2,
            };
            if let Err(error) = relayout_dialog(hwnd, &mut *ptr, point) {
                eprintln!("Dialog DPI update failed: {error}");
            }
        }
        return 1;
    }
    if message == WM_DESTROY {
        let _ = ACTIVE_SETTINGS_DIALOG.compare_exchange(
            hwnd.0 as isize,
            0,
            Ordering::AcqRel,
            Ordering::Relaxed,
        );
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogData;
        if !ptr.is_null() && !(*ptr).font.0.is_null() {
            let _ = DeleteObject((*ptr).font);
            (*ptr).font = HFONT::default();
        }
        return 0;
    }
    if message == WM_DRAWITEM {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogData;
        if !ptr.is_null() && draw_swatch(&*ptr, lparam.0 as *const DRAWITEMSTRUCT) {
            return 1;
        }
    }
    if message == WM_MOUSEWHEEL {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogData;
        if !ptr.is_null() && !(*ptr).viewport.0.is_null() {
            let _ = SendMessageW((*ptr).viewport, WM_MOUSEWHEEL, wparam, lparam);
            return 1;
        }
    }
    if message != WM_COMMAND {
        return 0;
    }

    match (wparam.0 & 0xffff) as i32 {
        id if id == IDOK.0 => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogData;
            if ptr.is_null() {
                return 1;
            }
            match collect_edits(hwnd, &mut *ptr) {
                Ok(edits) => {
                    let display = collect_display_edit(hwnd);
                    (*ptr).result = Some(SettingsDialogResult::Saved {
                        desktops: edits,
                        display,
                    });
                    if EndDialog(hwnd, 1).is_err() {
                        (*ptr).result = None;
                        return 0;
                    }
                }
                Err((control, message)) => {
                    let text: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
                    let title: Vec<u16> = (*ptr)
                        .strings
                        .dialog_invalid_title
                        .encode_utf16()
                        .chain(Some(0))
                        .collect();
                    let _ = MessageBoxW(
                        hwnd,
                        PCWSTR(text.as_ptr()),
                        PCWSTR(title.as_ptr()),
                        MB_OK | MB_ICONWARNING,
                    );
                    if let Ok(control) = GetDlgItem((*ptr).viewport, control) {
                        let _ = SetFocus(control);
                    }
                }
            }
            1
        }
        id if id == IDCANCEL.0 => {
            let _ = EndDialog(hwnd, 0);
            1
        }
        _ => 0,
    }
}

unsafe fn initialize_dialog(hwnd: HWND, data: &mut DialogData) -> io::Result<()> {
    apply_app_icon(hwnd);
    data.font = system_message_font(data.dpi)?;
    apply_font(hwnd, data.font);
    let instance = GetModuleHandleW(None).map_err(to_io)?;
    create_settings_controls(hwnd, data, instance.into())?;
    create_viewport(hwnd, data)?;
    apply_font_to_children(hwnd, data.font);
    let mut point = POINT::default();
    GetCursorPos(&mut point).map_err(to_io)?;
    relayout_dialog(hwnd, data, point)
}

unsafe fn apply_app_icon(hwnd: HWND) {
    let Ok(module) = GetModuleHandleW(None) else {
        return;
    };
    #[allow(clippy::manual_dangling_ptr)]
    let icon_id = PCWSTR(1usize as *const u16);
    if let Ok(big) = LoadImageW(
        module,
        icon_id,
        IMAGE_ICON,
        0,
        0,
        LR_DEFAULTSIZE | LR_SHARED,
    ) {
        let _ = SendMessageW(
            hwnd,
            WM_SETICON,
            WPARAM(ICON_BIG as usize),
            LPARAM(big.0 as isize),
        );
    }
    if let Ok(small) = LoadImageW(module, icon_id, IMAGE_ICON, 16, 16, LR_SHARED) {
        let _ = SendMessageW(
            hwnd,
            WM_SETICON,
            WPARAM(ICON_SMALL as usize),
            LPARAM(small.0 as isize),
        );
    }
}

unsafe fn relayout_dialog(hwnd: HWND, data: &mut DialogData, point: POINT) -> io::Result<()> {
    let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO {
        cbSize: mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(monitor, &mut info).as_bool() {
        return Err(io::Error::last_os_error());
    }
    let style = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
    let ex_style = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
    let mut frame = RECT::default();
    AdjustWindowRectExForDpi(&mut frame, style, false, ex_style, data.dpi).map_err(to_io)?;
    let available = (info.rcWork.bottom - info.rcWork.top - (frame.bottom - frame.top))
        .max(scale(HEADER_HEIGHT + FOOTER_HEIGHT + ROW_HEIGHT, data.dpi));
    data.layout = layout_with_limit(data.rows.len(), unscale(available, data.dpi));
    let (width, height) = scale_size(data.layout.width, data.layout.height, data.dpi);
    let mut outer = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    AdjustWindowRectExForDpi(&mut outer, style, false, ex_style, data.dpi).map_err(to_io)?;
    let work_width = (info.rcWork.right - info.rcWork.left).max(1);
    let outer_width = (outer.right - outer.left).min(work_width);
    let outer_height = outer.bottom - outer.top;
    let x = (info.rcWork.left + (work_width - outer_width) / 2).max(info.rcWork.left);
    let y = (info.rcWork.top + (info.rcWork.bottom - info.rcWork.top - outer_height) / 2)
        .max(info.rcWork.top);
    SetWindowPos(
        hwnd,
        HWND::default(),
        x,
        y,
        outer_width,
        outer_height,
        SWP_NOZORDER | SWP_NOACTIVATE,
    )
    .map_err(to_io)?;
    for (id, x, width) in [
        (HEADER_DESKTOP_ID, HEADER_DESKTOP_X, ROW_LABEL_WIDTH),
        (HEADER_NAME_ID, HEADER_NAME_X, NAME_WIDTH),
        (HEADER_COLOR_ID, HEADER_COLOR_X, COLOR_WIDTH),
    ] {
        position_control(
            hwnd,
            id,
            x,
            HEADER_Y,
            width,
            HEADER_HEIGHT_CONTROL,
            data.dpi,
        )?;
    }
    position_settings_controls(hwnd, data)?;
    for (id, x) in [
        (IDOK.0, LAYOUT_BUTTON_SAVE_X),
        (IDCANCEL.0, LAYOUT_BUTTON_CANCEL_X),
    ] {
        position_control(
            hwnd,
            id,
            x,
            data.layout.footer_row_y(),
            BUTTON_WIDTH,
            BUTTON_HEIGHT,
            data.dpi,
        )?;
    }
    let rect = viewport_rect(data.layout, data.dpi);
    SetWindowPos(
        data.viewport,
        HWND::default(),
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
        SWP_NOZORDER | SWP_NOACTIVATE,
    )
    .map_err(to_io)?;
    update_scroll(data.viewport, data, data.scroll_position);
    Ok(())
}

unsafe fn create_viewport(hwnd: HWND, data: &mut DialogData) -> io::Result<()> {
    let rect = viewport_rect(data.layout, data.dpi);
    let class: Vec<u16> = VIEWPORT_CLASS.encode_utf16().chain(Some(0)).collect();
    let instance = GetModuleHandleW(None).map_err(to_io)?;
    let viewport = CreateWindowExW(
        Default::default(),
        PCWSTR(class.as_ptr()),
        PCWSTR::null(),
        WS_CHILD | WS_VISIBLE | WS_VSCROLL | WS_CLIPCHILDREN,
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
        hwnd,
        HMENU(VIEWPORT_ID as usize as *mut _),
        instance,
        None,
    )
    .map_err(to_io)?;
    data.viewport = viewport;
    create_row_controls(viewport, data, instance.into())?;
    apply_font_to_children(viewport, data.font);
    SetWindowLongPtrW(viewport, GWLP_USERDATA, data as *mut DialogData as isize);
    update_scroll(viewport, data, 0);
    Ok(())
}

unsafe extern "system" fn viewport_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogData;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    if message == WM_DRAWITEM {
        let parent = GetParent(hwnd).unwrap_or_default();
        return SendMessageW(parent, WM_DRAWITEM, wparam, lparam);
    }
    if message == WM_COMMAND && (wparam.0 >> 16) & 0xffff == 0 {
        let id = (wparam.0 & 0xffff) as i32;
        if let Some(color_id) = picker_color_id(&(*ptr).rows, id) {
            choose_color(hwnd, color_id, &mut (*ptr).custom_colors);
            return LRESULT(0);
        }
    }
    let data = &mut *ptr;
    match message {
        WM_VSCROLL => {
            scroll_by_command(hwnd, data, (wparam.0 & 0xffff) as u16);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as u16 as i16) as i32;
            let (remainder, offset) = layout::wheel_scroll(data.wheel_remainder, delta);
            data.wheel_remainder = remainder;
            if offset != 0 {
                update_scroll(
                    hwnd,
                    data,
                    data.scroll_position
                        .saturating_add(scale_signed(offset, data.dpi)),
                );
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xffff) as i32;
            let notification = ((wparam.0 >> 16) & 0xffff) as u16;
            if notification == 0x0300 {
                if let Some(controls) = data
                    .rows
                    .iter()
                    .find(|row| row.ids.color == id)
                    .and_then(|row| row.controls)
                {
                    let _ = InvalidateRect(controls.swatch, None, true);
                }
            } else if notification == 0x0100 {
                if let Some(row_index) = data
                    .rows
                    .iter()
                    .position(|row| row.ids.name == id || row.ids.color == id)
                {
                    ensure_row_visible(hwnd, data, row_index);
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn register_viewport_class() {
    REGISTER_VIEWPORT.get_or_init(|| unsafe {
        let name: Vec<u16> = VIEWPORT_CLASS.encode_utf16().chain(Some(0)).collect();
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(viewport_proc),
            hInstance: instance.into(),
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            lpszClassName: PCWSTR(name.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassW(&class);
    });
}

#[cfg(test)]
mod tests {
    use super::controls::picker_color_id;
    use super::layout::row_ids;
    use super::{DesktopEdit, EditRow};
    use crate::desktop::model::DesktopInfo;

    #[test]
    fn row_count_matches_each_desktop_and_picker_targets_its_own_color() {
        let rows: Vec<_> = (0..128)
            .map(|index| {
                let ids = row_ids(index).unwrap();
                EditRow {
                    edit: DesktopEdit {
                        guid: format!("{{{index}}}"),
                        name: format!("Desktop {index}"),
                        color: "#123456".into(),
                    },
                    index,
                    ids,
                    controls: None,
                }
            })
            .collect();
        assert_eq!(rows.len(), 128);
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(picker_color_id(&rows, row.ids.picker), Some(row.ids.color));
            assert_eq!(picker_color_id(&rows, row.ids.swatch), Some(row.ids.color));
            assert_eq!(row.edit.guid, format!("{{{index}}}"));
        }
        assert_eq!(picker_color_id(&rows, -1), None);
    }

    #[test]
    fn edits_keep_guid_identity_and_validate_colors() {
        let desktop = DesktopInfo {
            guid: "{A}".into(),
            index: 0,
            name: "Work".into(),
            color: "#123456".into(),
        };
        let edit = DesktopEdit {
            guid: desktop.guid.clone(),
            name: " Work Updated ".into(),
            color: "#abcdef".into(),
        };
        assert_eq!(edit.guid, desktop.guid);
        assert_eq!(
            crate::config::normalize_color(&edit.color).unwrap(),
            "#ABCDEF"
        );
    }
}
