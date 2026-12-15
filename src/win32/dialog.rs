use std::{io, mem, ptr, sync::OnceLock};

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            CreateFontIndirectW, CreateSolidBrush, DeleteObject, DrawFocusRect, FrameRect,
            GetMonitorInfoW, GetSysColorBrush, InvalidateRect, MonitorFromPoint, COLOR_BTNFACE,
            HFONT, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        },
        System::{LibraryLoader::GetModuleHandleW, WindowsProgramming::MulDiv},
        UI::{
            Controls::{
                Dialogs::{ChooseColorW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW},
                SetScrollInfo, DRAWITEMSTRUCT,
            },
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow},
            Input::KeyboardAndMouse::SetFocus,
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DialogBoxIndirectParamW, EndDialog,
                EnumChildWindows, GetClientRect, GetCursorPos, GetDlgItem, GetScrollInfo,
                GetWindowLongPtrW, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
                MessageBoxW, RegisterClassW, SendMessageW, SetWindowLongPtrW, SetWindowPos,
                SetWindowTextW, SystemParametersInfoW, DLGTEMPLATE, GWLP_USERDATA, GWL_EXSTYLE,
                GWL_STYLE, IDCANCEL, IDOK, MB_ICONWARNING, MB_OK, NONCLIENTMETRICSW, SB_VERT,
                SCROLLINFO, SIF_PAGE, SIF_POS, SIF_RANGE, SIF_TRACKPOS, SPI_GETNONCLIENTMETRICS,
                SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, WM_COMMAND, WM_DESTROY, WM_DPICHANGED,
                WM_DRAWITEM, WM_INITDIALOG, WM_MOUSEWHEEL, WM_SETFONT, WM_VSCROLL, WNDCLASSW,
                WS_BORDER, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_OVERLAPPED, WS_SYSMENU,
                WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
            },
        },
    },
};

const VIEWPORT_ID: i32 = 10;
const ROW_ID_BASE: usize = 1_000;
const ROW_ID_STRIDE: usize = 5;
const MAX_ROWS: usize = (u16::MAX as usize - (ROW_ID_BASE + ROW_ID_STRIDE - 1)) / ROW_ID_STRIDE + 1;
const ROW_HEIGHT: i32 = 32;
const WHEEL_DELTA: i32 = 120;
const LAYOUT_WIDTH: i32 = 460;
const HEADER_HEIGHT: i32 = 42;
const FOOTER_HEIGHT: i32 = 52;
const ROW_LABEL_X: i32 = 20;
const ROW_LABEL_WIDTH: i32 = 72;
const NAME_X: i32 = 100;
const NAME_WIDTH: i32 = 160;
const SWATCH_X: i32 = 270;
const SWATCH_WIDTH: i32 = 24;
const COLOR_X: i32 = 300;
const COLOR_WIDTH: i32 = 76;
const PICKER_X: i32 = 384;
const PICKER_WIDTH: i32 = 56;
const HEADER_Y: i32 = 16;
const HEADER_HEIGHT_CONTROL: i32 = 20;
const ROW_Y: i32 = 42;
const CONTROL_HEIGHT: i32 = 24;
const MAX_DIALOG_HEIGHT: i32 = 760;
const DIALOG_STYLE: u32 = WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | 0x0000_0080 | 0x0000_0040;
const HEADER_DESKTOP_ID: i32 = 20;
const HEADER_NAME_ID: i32 = 21;
const HEADER_COLOR_ID: i32 = 22;
const HEADER_COLOR_X: i32 = SWATCH_X;
const LAYOUT_BUTTON_SAVE_X: i32 = 272;
const LAYOUT_BUTTON_CANCEL_X: i32 = 360;
const BUTTON_WIDTH: i32 = 80;
const BUTTON_HEIGHT: i32 = 26;
const DEFAULT_COLORREF: u32 = 0x00EB_6325;
const VIEWPORT_CLASS: &str = "TagDesktopNamesColorsViewport";
static mut CHOOSE_CUSTOM: [COLORREF; 16] = [COLORREF(0); 16];
static REGISTER_VIEWPORT: OnceLock<()> = OnceLock::new();

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DesktopEdit {
    pub guid: String,
    pub name: String,
    pub color: String,
}

#[derive(Clone, Copy)]
struct RowIds {
    label: i32,
    name: i32,
    color: i32,
    picker: i32,
    swatch: i32,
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
    viewport: HWND,
    result: Option<Vec<DesktopEdit>>,
    initialization_error: Option<String>,
    scroll_position: i32,
    wheel_remainder: i32,
    font: HFONT,
    dpi: u32,
    layout: Layout,
    strings: &'static crate::i18n::Strings,
}

pub fn edit_all_desktops(
    desktops: &[crate::desktop::model::DesktopInfo],
    strings: &'static crate::i18n::Strings,
) -> io::Result<Option<Vec<DesktopEdit>>> {
    if desktops.is_empty() {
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
        viewport: HWND::default(),
        result: None,
        initialization_error: None,
        scroll_position: 0,
        wheel_remainder: 0,
        font: HFONT::default(),
        dpi: 96,
        layout: layout(desktops.len()),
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

fn row_ids(row: usize) -> io::Result<RowIds> {
    if row >= MAX_ROWS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "too many virtual desktops for Win32 control IDs",
        ));
    }
    let base = ROW_ID_BASE
        .checked_add(row.checked_mul(ROW_ID_STRIDE).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "too many virtual desktops")
        })?)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "too many virtual desktops"))?;
    let id = |offset: usize| {
        i32::try_from(base + offset)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "too many virtual desktops"))
    };
    Ok(RowIds {
        label: id(0)?,
        name: id(1)?,
        color: id(2)?,
        picker: id(3)?,
        swatch: id(4)?,
    })
}

unsafe extern "system" fn dialog_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    if message == WM_INITDIALOG {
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
                    (*ptr).result = Some(edits);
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
                    if let Ok(control) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(
                        (*ptr).viewport,
                        control,
                    ) {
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
    data.font = system_message_font(data.dpi)?;
    apply_font(hwnd, data.font);
    create_viewport(hwnd, data)?;
    apply_font_to_children(hwnd, data.font);
    let mut point = POINT::default();
    GetCursorPos(&mut point).map_err(to_io)?;
    relayout_dialog(hwnd, data, point)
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
    let style = windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(GetWindowLongW(
        hwnd, GWL_STYLE,
    ) as u32);
    let ex_style = windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(GetWindowLongW(
        hwnd,
        GWL_EXSTYLE,
    ) as u32);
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
    let outer_width = outer.right - outer.left;
    let outer_height = outer.bottom - outer.top;
    let x = info.rcWork.left + (info.rcWork.right - info.rcWork.left - outer_width) / 2;
    let y = info.rcWork.top + (info.rcWork.bottom - info.rcWork.top - outer_height) / 2;
    let previous_dialog_data = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    let previous_viewport_data = SetWindowLongPtrW(data.viewport, GWLP_USERDATA, 0);
    let move_result = SetWindowPos(
        hwnd,
        HWND::default(),
        x,
        y,
        outer_width,
        outer_height,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
    SetWindowLongPtrW(data.viewport, GWLP_USERDATA, previous_viewport_data);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, previous_dialog_data);
    move_result.map_err(to_io)?;
    for (id, x, width) in [
        (HEADER_DESKTOP_ID, ROW_LABEL_X, ROW_LABEL_WIDTH),
        (HEADER_NAME_ID, NAME_X, NAME_WIDTH),
        (HEADER_COLOR_ID, SWATCH_X, COLOR_WIDTH),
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
    for (id, x) in [
        (IDOK.0, LAYOUT_BUTTON_SAVE_X),
        (IDCANCEL.0, LAYOUT_BUTTON_CANCEL_X),
    ] {
        position_control(
            hwnd,
            id,
            x,
            data.layout.height - 38,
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

unsafe fn position_control(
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

fn system_message_font(target_dpi: u32) -> io::Result<HFONT> {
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

unsafe fn apply_font(hwnd: HWND, font: HFONT) {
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

unsafe fn apply_font_to_children(hwnd: HWND, font: HFONT) {
    let _ = EnumChildWindows(hwnd, Some(set_child_font), LPARAM(font.0 as isize));
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Layout {
    width: i32,
    height: i32,
    viewport_height: i32,
    max_scroll: i32,
}

fn layout(rows: usize) -> Layout {
    layout_with_limit(rows, MAX_DIALOG_HEIGHT)
}

fn layout_with_limit(rows: usize, limit: i32) -> Layout {
    let row_height = (rows.min(MAX_ROWS) as i32).saturating_mul(ROW_HEIGHT);
    let natural = HEADER_HEIGHT + row_height + FOOTER_HEIGHT;
    let height = natural.min(limit.max(HEADER_HEIGHT + ROW_HEIGHT + FOOTER_HEIGHT));
    let viewport_height = (height - HEADER_HEIGHT - FOOTER_HEIGHT).max(0);
    Layout {
        width: LAYOUT_WIDTH,
        height,
        viewport_height,
        max_scroll: row_height.saturating_sub(viewport_height).max(0),
    }
}

fn scale_signed(value: i32, dpi: u32) -> i32 {
    unsafe { MulDiv(value, dpi.max(1) as i32, 96) }
}

fn scale(value: i32, dpi: u32) -> i32 {
    scale_signed(value, dpi).max(0)
}

fn unscale(value: i32, dpi: u32) -> i32 {
    unsafe { MulDiv(value, 96, dpi.max(1) as i32) }
}

fn scale_point(x: i32, y: i32, dpi: u32) -> (i32, i32) {
    (scale_signed(x, dpi), scale_signed(y, dpi))
}

fn scale_size(width: i32, height: i32, dpi: u32) -> (i32, i32) {
    (scale(width, dpi), scale(height, dpi))
}

#[cfg(test)]
fn dialog_dimensions(rows: usize, dpi: u32) -> (i32, i32) {
    let dimensions = layout(rows);
    scale_size(dimensions.width, dimensions.height, dpi)
}

fn viewport_rect(dimensions: Layout, dpi: u32) -> RECT {
    let (left, top) = scale_point(0, ROW_Y, dpi);
    let (width, height) = scale_size(dimensions.width, dimensions.viewport_height, dpi);
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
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
        windows::Win32::UI::WindowsAndMessaging::HMENU(VIEWPORT_ID as usize as *mut _),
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

unsafe fn create_row_controls(
    viewport: HWND,
    data: &mut DialogData,
    instance: windows::Win32::Foundation::HINSTANCE,
) -> io::Result<()> {
    for row in &mut data.rows {
        let label = format!("{} {}", data.strings.desktop_prefix, row.index + 1);
        let label_hwnd = create_control(
            viewport,
            instance,
            "STATIC",
            &label,
            row.ids.label,
            WS_CHILD
                | WS_VISIBLE
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    windows::Win32::System::SystemServices::SS_CENTERIMAGE.0,
                ),
        )?;
        let name_hwnd = create_control(
            viewport,
            instance,
            "EDIT",
            &row.edit.name,
            row.ids.name,
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_BORDER
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    windows::Win32::UI::WindowsAndMessaging::ES_AUTOHSCROLL as u32,
                ),
        )?;
        let color_hwnd = create_control(
            viewport,
            instance,
            "EDIT",
            &row.edit.color,
            row.ids.color,
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_BORDER
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    windows::Win32::UI::WindowsAndMessaging::ES_AUTOHSCROLL as u32,
                ),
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
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    windows::Win32::System::SystemServices::SS_OWNERDRAW.0
                        | windows::Win32::System::SystemServices::SS_NOTIFY.0,
                ),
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

unsafe fn create_control(
    parent: HWND,
    instance: windows::Win32::Foundation::HINSTANCE,
    class_name: &str,
    title: &str,
    id: i32,
    style: windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE,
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
        windows::Win32::UI::WindowsAndMessaging::HMENU(id as usize as *mut _),
        instance,
        None,
    )
    .map_err(to_io)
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
        let parent = windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd).unwrap_or_default();
        return SendMessageW(parent, WM_DRAWITEM, wparam, lparam);
    }
    if message == WM_COMMAND && (wparam.0 >> 16) & 0xffff == 0 {
        let id = (wparam.0 & 0xffff) as i32;
        if let Some(color_id) = picker_color_id(&(*ptr).rows, id) {
            choose_color(hwnd, color_id);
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
            let (remainder, offset) = wheel_scroll(data.wheel_remainder, delta);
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

fn picker_color_id(rows: &[EditRow], picker_id: i32) -> Option<i32> {
    rows.iter()
        .find(|row| row.ids.picker == picker_id || row.ids.swatch == picker_id)
        .map(|row| row.ids.color)
}

fn scroll_position(position: i32, content_height: i32, viewport_height: i32) -> i32 {
    let max_position = content_height.saturating_sub(viewport_height.max(1)).max(0);
    position.clamp(0, max_position)
}

fn wheel_scroll(remainder: i32, delta: i32) -> (i32, i32) {
    let total = remainder.saturating_add(delta);
    let notches = total / WHEEL_DELTA;
    (total % WHEEL_DELTA, notches.saturating_mul(-ROW_HEIGHT))
}

unsafe fn scroll_by_command(hwnd: HWND, data: &mut DialogData, command: u16) {
    let mut scroll = SCROLLINFO {
        cbSize: mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_POS | SIF_TRACKPOS | SIF_PAGE,
        ..Default::default()
    };
    let _ = GetScrollInfo(hwnd, SB_VERT, &mut scroll);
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

unsafe fn ensure_row_visible(hwnd: HWND, data: &mut DialogData, row: usize) {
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

unsafe fn update_scroll(hwnd: HWND, data: &mut DialogData, position: i32) {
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
    let previous_viewport_data = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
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
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, previous_viewport_data);
}

unsafe fn draw_swatch(data: &DialogData, item: *const DRAWITEMSTRUCT) -> bool {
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
    let color = colorref_from_hex(&get_text(data.viewport, row.ids.color));
    let brush = CreateSolidBrush(color);
    if brush.0.is_null() {
        return false;
    }
    let _ = windows::Win32::Graphics::Gdi::FillRect(item.hDC, &item.rcItem, brush);
    let border = CreateSolidBrush(COLORREF(0x0080_8080));
    if !border.0.is_null() {
        let _ = FrameRect(item.hDC, &item.rcItem, border);
        let _ = DeleteObject(border);
    }
    if item.itemState.0 & windows::Win32::UI::Controls::ODS_FOCUS.0 != 0 {
        let _ = DrawFocusRect(item.hDC, &item.rcItem);
    }
    let _ = DeleteObject(brush);
    true
}

unsafe fn collect_edits(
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

unsafe fn set_text(hwnd: HWND, id: i32, text: &str) {
    if let Ok(control) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, id) {
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let _ = SetWindowTextW(control, PCWSTR(wide.as_ptr()));
    }
}
unsafe fn get_text(hwnd: HWND, id: i32) -> String {
    let Ok(control) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, id) else {
        return String::new();
    };
    let length = GetWindowTextLengthW(control).max(0) as usize;
    let mut buffer = vec![0u16; length + 1];
    let copied = GetWindowTextW(control, &mut buffer).max(0) as usize;
    String::from_utf16_lossy(&buffer[..copied.min(length)])
}
fn colorref_from_hex(value: &str) -> COLORREF {
    let default = COLORREF(DEFAULT_COLORREF);
    let Ok(normalized) = crate::config::normalize_color(value) else {
        return default;
    };
    let rgb = u32::from_str_radix(&normalized[1..], 16).unwrap_or(0x2563EB);
    COLORREF(((rgb & 0x0000FF) << 16) | (rgb & 0x00FF00) | ((rgb & 0xFF0000) >> 16))
}

unsafe fn choose_color(hwnd: HWND, color_id: i32) {
    let color = colorref_from_hex(&get_text(hwnd, color_id));
    let mut cc = CHOOSECOLORW {
        lStructSize: mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hwnd,
        rgbResult: color,
        lpCustColors: ptr::addr_of_mut!(CHOOSE_CUSTOM).cast::<COLORREF>(),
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

fn dialog_style() -> u32 {
    DIALOG_STYLE
}

fn build_template(rows: usize, strings: &'static crate::i18n::Strings) -> Vec<u8> {
    let mut out = Vec::new();
    push_u32(&mut out, dialog_style());
    push_u32(&mut out, 0);
    push_u16(&mut out, 5);
    let dimensions = layout(rows);
    for value in [10i16, 10, dimensions.width as i16, dimensions.height as i16] {
        push_u16(&mut out, value as u16);
    }
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_string(&mut out, strings.dialog_title);
    push_u16(&mut out, 8);
    push_string(&mut out, "MS Shell Dlg");
    for (x, width, id, label) in [
        (
            ROW_LABEL_X,
            ROW_LABEL_WIDTH,
            HEADER_DESKTOP_ID,
            strings.dialog_col_desktop,
        ),
        (NAME_X, NAME_WIDTH, HEADER_NAME_ID, strings.dialog_col_name),
        (
            HEADER_COLOR_X,
            COLOR_WIDTH,
            HEADER_COLOR_ID,
            strings.dialog_col_color,
        ),
    ] {
        item(
            &mut out,
            DialogItem {
                style: 0x5002_0000,
                class: 0x0082,
                x: x as i16,
                y: 12,
                width: width as i16,
                height: 12,
                id,
                title: label,
            },
        );
    }
    item(
        &mut out,
        DialogItem {
            style: 0x5001_0000,
            class: 0x0080,
            x: LAYOUT_BUTTON_SAVE_X as i16,
            y: (dimensions.height - FOOTER_HEIGHT + 12) as i16,
            width: BUTTON_WIDTH as i16,
            height: BUTTON_HEIGHT as i16,
            id: IDOK.0,
            title: strings.dialog_save,
        },
    );
    item(
        &mut out,
        DialogItem {
            style: 0x5001_0000,
            class: 0x0080,
            x: LAYOUT_BUTTON_CANCEL_X as i16,
            y: (dimensions.height - FOOTER_HEIGHT + 12) as i16,
            width: BUTTON_WIDTH as i16,
            height: BUTTON_HEIGHT as i16,
            id: IDCANCEL.0,
            title: strings.dialog_cancel,
        },
    );
    out
}

struct DialogItem {
    style: u32,
    class: u16,
    x: i16,
    y: i16,
    width: i16,
    height: i16,
    id: i32,
    title: &'static str,
}

fn item(out: &mut Vec<u8>, item: DialogItem) {
    align4(out);
    push_u32(out, item.style);
    push_u32(out, 0);
    for n in [item.x, item.y, item.width, item.height] {
        push_u16(out, n as u16);
    }
    push_u16(out, item.id as u16);
    push_u16(out, 0xffff);
    push_u16(out, item.class);
    push_string(out, item.title);
    push_u16(out, 0);
}

fn align4(out: &mut Vec<u8>) {
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}
fn push_u16(out: &mut Vec<u8>, n: u16) {
    out.extend_from_slice(&n.to_le_bytes());
}
fn push_u32(out: &mut Vec<u8>, n: u32) {
    out.extend_from_slice(&n.to_le_bytes());
}
fn push_string(out: &mut Vec<u8>, s: &str) {
    for unit in s.encode_utf16() {
        push_u16(out, unit);
    }
    push_u16(out, 0);
}
fn to_io(error: windows::core::Error) -> io::Error {
    io::Error::other(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::{
        colorref_from_hex, dialog_dimensions, layout, picker_color_id, row_ids, scale,
        scale_signed, scroll_position, unscale, wheel_scroll, DesktopEdit, EditRow, MAX_ROWS,
        ROW_HEIGHT, ROW_ID_BASE, ROW_ID_STRIDE,
    };
    use crate::desktop::model::DesktopInfo;
    use windows::Win32::UI::WindowsAndMessaging::{IDCANCEL, IDOK};

    #[test]
    fn row_control_ids_are_unique_and_avoid_dialog_buttons() {
        let first = row_ids(0).unwrap();
        let second = row_ids(1).unwrap();
        let first_ids = [
            first.label,
            first.name,
            first.color,
            first.picker,
            first.swatch,
        ];
        let second_ids = [
            second.label,
            second.name,
            second.color,
            second.picker,
            second.swatch,
        ];
        assert_eq!(first_ids[0], ROW_ID_BASE as i32);
        assert_eq!(second_ids[0] - first_ids[0], ROW_ID_STRIDE as i32);
        for id in first_ids.into_iter().chain(second_ids) {
            assert!((0..=u16::MAX as i32).contains(&id));
            assert_ne!(id, IDOK.0);
            assert_ne!(id, IDCANCEL.0);
        }
    }

    #[test]
    fn row_ids_cover_supported_boundary_without_wrapping() {
        let last = row_ids(MAX_ROWS - 1).unwrap();
        let ids = [last.label, last.name, last.color, last.picker, last.swatch];
        assert!(ids
            .into_iter()
            .all(|id| (0..=u16::MAX as i32).contains(&id)));
        assert!(row_ids(MAX_ROWS).is_err());
    }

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
    fn layout_sizes_to_rows_then_clamps_to_scrollable_working_height() {
        let one = layout(1);
        let many = layout(8);
        let capped = layout(100);
        assert!(one.height < many.height);
        assert!(many.height < capped.height);
        assert_eq!(capped.height, 760);
        assert!(capped.max_scroll > 0);
        assert_eq!(
            dialog_dimensions(4, 192),
            (one.width * 2, layout(4).height * 2)
        );
    }

    #[test]
    fn requested_geometry_stays_aligned_at_multiple_dpis() {
        use super::{
            viewport_rect, BUTTON_HEIGHT, BUTTON_WIDTH, COLOR_X, CONTROL_HEIGHT, DIALOG_STYLE,
            FOOTER_HEIGHT, HEADER_HEIGHT, LAYOUT_BUTTON_CANCEL_X, LAYOUT_BUTTON_SAVE_X, NAME_X,
            PICKER_X, ROW_LABEL_X, SWATCH_X,
        };
        use windows::Win32::UI::WindowsAndMessaging::{WS_CAPTION, WS_POPUP, WS_SYSMENU};
        assert_eq!(DIALOG_STYLE & WS_POPUP.0, 0);
        assert_eq!(DIALOG_STYLE & WS_CAPTION.0, WS_CAPTION.0);
        assert_eq!(DIALOG_STYLE & WS_SYSMENU.0, WS_SYSMENU.0);
        assert_eq!(
            [ROW_LABEL_X, NAME_X, SWATCH_X, COLOR_X, PICKER_X],
            [20, 100, 270, 300, 384]
        );
        let geometry = layout(3);
        assert_eq!(geometry.height, 42 + 3 * 32 + 52);
        assert_eq!(geometry.viewport_height, 3 * 32);
        assert_eq!(geometry.height - 38 + BUTTON_HEIGHT, geometry.height - 12);
        assert_eq!(
            LAYOUT_BUTTON_SAVE_X + BUTTON_WIDTH + 8,
            LAYOUT_BUTTON_CANCEL_X
        );
        assert!(LAYOUT_BUTTON_CANCEL_X + BUTTON_WIDTH <= geometry.width);
        assert_eq!((HEADER_HEIGHT, FOOTER_HEIGHT, CONTROL_HEIGHT), (42, 52, 24));
        for dpi in [96, 144, 192] {
            let viewport = viewport_rect(geometry, dpi);
            assert_eq!(viewport.left, 0);
            assert_eq!(viewport.top, scale(42, dpi));
            assert_eq!(viewport.bottom, scale(42, dpi) + scale(96, dpi));
            assert_eq!(scale(CONTROL_HEIGHT, dpi), (24 * dpi / 96) as i32);
        }
    }

    #[test]
    fn dpi_scaling_and_scroll_boundaries_are_stable() {
        assert_eq!(scale(100, 96), 100);
        assert_eq!(scale(100, 144), 150);
        assert_eq!(scale_signed(-10, 144), -15);
        assert_eq!(unscale(-15, 144), -10);
        assert_eq!(scroll_position(-10, 500, 100), 0);
        assert_eq!(scroll_position(500, 500, 100), 400);
        assert_eq!(scroll_position(5, 50, 100), 0);
        assert_eq!(wheel_scroll(0, 60), (60, 0));
        assert_eq!(wheel_scroll(60, 60), (0, -ROW_HEIGHT));
        assert_eq!(wheel_scroll(0, -120), (0, ROW_HEIGHT));
    }

    #[test]
    fn color_picker_initializes_from_current_hex_color() {
        assert_eq!(colorref_from_hex("#123456").0, 0x00563412);
    }

    #[test]
    fn color_picker_uses_fallback_for_invalid_hex_color() {
        assert_eq!(colorref_from_hex("invalid").0, 0x00EB6325);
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
