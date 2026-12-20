use windows::Win32::UI::WindowsAndMessaging::{
    IDCANCEL, IDOK, WS_CAPTION, WS_OVERLAPPED, WS_SYSMENU,
};

use super::layout::{
    layout, BUTTON_HEIGHT, BUTTON_WIDTH, COLOR_WIDTH, HEADER_COLOR_X, HEADER_DESKTOP_X,
    HEADER_NAME_X, LAYOUT_BUTTON_CANCEL_X, LAYOUT_BUTTON_SAVE_X, NAME_WIDTH, ROW_LABEL_WIDTH,
};

pub(super) const DIALOG_STYLE: u32 =
    WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | 0x0000_0080 | 0x0000_0040;
pub(super) const HEADER_DESKTOP_ID: i32 = 20;
pub(super) const HEADER_NAME_ID: i32 = 21;
pub(super) const HEADER_COLOR_ID: i32 = 22;

fn dialog_style() -> u32 {
    DIALOG_STYLE
}

pub(super) fn build_template(rows: usize, strings: &'static crate::i18n::Strings) -> Vec<u32> {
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
            HEADER_DESKTOP_X,
            ROW_LABEL_WIDTH,
            HEADER_DESKTOP_ID,
            strings.dialog_col_desktop,
        ),
        (
            HEADER_NAME_X,
            NAME_WIDTH,
            HEADER_NAME_ID,
            strings.dialog_col_name,
        ),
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
                y: 28,
                width: width as i16,
                height: 18,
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
            y: dimensions.footer_row_y() as i16,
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
            y: dimensions.footer_row_y() as i16,
            width: BUTTON_WIDTH as i16,
            height: BUTTON_HEIGHT as i16,
            id: IDCANCEL.0,
            title: strings.dialog_cancel,
        },
    );
    align4(&mut out);
    let (chunks, _) = out.as_chunks::<4>();
    chunks.iter().copied().map(u32::from_ne_bytes).collect()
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
