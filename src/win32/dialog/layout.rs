use std::io;

use windows::Win32::{Foundation::RECT, System::WindowsProgramming::MulDiv};

pub(super) const ROW_ID_BASE: usize = 1_000;
pub(super) const ROW_ID_STRIDE: usize = 5;
pub(super) const MAX_ROWS: usize =
    (u16::MAX as usize - (ROW_ID_BASE + ROW_ID_STRIDE - 1)) / ROW_ID_STRIDE + 1;

pub(super) const ROW_HEIGHT: i32 = 32;
pub(super) const WHEEL_DELTA: i32 = 120;
pub(super) const LAYOUT_WIDTH: i32 = 468;

pub(super) const GROUP_X: i32 = 12;
pub(super) const GROUP_WIDTH: i32 = 444;
pub(super) const DESKTOPS_GROUP_Y: i32 = 10;

pub(super) const HEADER_Y: i32 = 28;
pub(super) const HEADER_HEIGHT_CONTROL: i32 = 18;
pub(super) const ROW_Y: i32 = 48;
pub(super) const HEADER_HEIGHT: i32 = ROW_Y;

pub(super) const VIEWPORT_X: i32 = 14;
pub(super) const VIEWPORT_WIDTH: i32 = 440;

// Row control X coordinates relative to viewport.
pub(super) const ROW_LABEL_X: i32 = 10;
pub(super) const ROW_LABEL_WIDTH: i32 = 68;
pub(super) const NAME_X: i32 = 84;
pub(super) const NAME_WIDTH: i32 = 156;
pub(super) const SWATCH_X: i32 = 248;
pub(super) const SWATCH_WIDTH: i32 = 24;
pub(super) const COLOR_X: i32 = 278;
pub(super) const COLOR_WIDTH: i32 = 74;
pub(super) const PICKER_X: i32 = 358;
pub(super) const PICKER_WIDTH: i32 = 58;

// Column header X coordinates relative to dialog.
pub(super) const HEADER_DESKTOP_X: i32 = VIEWPORT_X + ROW_LABEL_X;
pub(super) const HEADER_NAME_X: i32 = VIEWPORT_X + NAME_X;
pub(super) const HEADER_COLOR_X: i32 = VIEWPORT_X + SWATCH_X;

pub(super) const CONTROL_HEIGHT: i32 = 24;
pub(super) const COMBO_DROPDOWN_HEIGHT: i32 = 150;
pub(super) const MAX_DIALOG_HEIGHT: i32 = 760;

// Below viewport: 10px group bottom + 10px gap + 112px Display group + 10px gap
// + 26px footer + 12px bottom margin = 180px.
pub(super) const DESKTOPS_GROUP_BOTTOM_PAD: i32 = 10;
pub(super) const SECTION_GAP: i32 = 10;
pub(super) const DISPLAY_GROUP_HEIGHT: i32 = 112;
pub(super) const BUTTON_WIDTH: i32 = 80;
pub(super) const BUTTON_HEIGHT: i32 = 26;
pub(super) const FOOTER_BOTTOM_PAD: i32 = 12;
pub(super) const FOOTER_HEIGHT: i32 = DESKTOPS_GROUP_BOTTOM_PAD
    + SECTION_GAP
    + DISPLAY_GROUP_HEIGHT
    + SECTION_GAP
    + BUTTON_HEIGHT
    + FOOTER_BOTTOM_PAD;

pub(super) const LAYOUT_BUTTON_SAVE_X: i32 = 288;
pub(super) const LAYOUT_BUTTON_CANCEL_X: i32 = 376;

#[derive(Clone, Copy)]
pub(super) struct RowIds {
    pub(super) label: i32,
    pub(super) name: i32,
    pub(super) color: i32,
    pub(super) picker: i32,
    pub(super) swatch: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Layout {
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) viewport_height: i32,
    #[allow(dead_code)]
    pub(super) max_scroll: i32,
}

impl Layout {
    pub(super) fn desktops_group_height(self) -> i32 {
        (ROW_Y - DESKTOPS_GROUP_Y) + self.viewport_height + DESKTOPS_GROUP_BOTTOM_PAD
    }

    pub(super) fn display_group_y(self) -> i32 {
        ROW_Y + self.viewport_height + DESKTOPS_GROUP_BOTTOM_PAD + SECTION_GAP
    }

    pub(super) fn footer_row_y(self) -> i32 {
        self.display_group_y() + DISPLAY_GROUP_HEIGHT + SECTION_GAP
    }
}

pub(super) fn row_ids(row: usize) -> io::Result<RowIds> {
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

pub(super) fn layout(rows: usize) -> Layout {
    layout_with_limit(rows, MAX_DIALOG_HEIGHT)
}

pub(super) fn layout_with_limit(rows: usize, limit: i32) -> Layout {
    let row_height = (rows.min(MAX_ROWS) as i32).saturating_mul(ROW_HEIGHT);
    let natural = HEADER_HEIGHT + row_height.max(ROW_HEIGHT) + FOOTER_HEIGHT;
    let height = natural.min(limit.max(HEADER_HEIGHT + ROW_HEIGHT + FOOTER_HEIGHT));
    let viewport_height = (height - HEADER_HEIGHT - FOOTER_HEIGHT).max(0);
    Layout {
        width: LAYOUT_WIDTH,
        height,
        viewport_height,
        max_scroll: row_height.saturating_sub(viewport_height).max(0),
    }
}

pub(super) fn scale_signed(value: i32, dpi: u32) -> i32 {
    unsafe { MulDiv(value, dpi.max(1) as i32, 96) }
}

pub(super) fn scale(value: i32, dpi: u32) -> i32 {
    scale_signed(value, dpi).max(0)
}

pub(super) fn unscale(value: i32, dpi: u32) -> i32 {
    unsafe { MulDiv(value, 96, dpi.max(1) as i32) }
}

pub(super) fn scale_point(x: i32, y: i32, dpi: u32) -> (i32, i32) {
    (scale_signed(x, dpi), scale_signed(y, dpi))
}

pub(super) fn scale_size(width: i32, height: i32, dpi: u32) -> (i32, i32) {
    (scale(width, dpi), scale(height, dpi))
}

#[cfg(test)]
fn dialog_dimensions(rows: usize, dpi: u32) -> (i32, i32) {
    let dimensions = layout(rows);
    scale_size(dimensions.width, dimensions.height, dpi)
}

pub(super) fn viewport_rect(dimensions: Layout, dpi: u32) -> RECT {
    let (left, top) = scale_point(VIEWPORT_X, ROW_Y, dpi);
    let (width, height) = scale_size(VIEWPORT_WIDTH, dimensions.viewport_height, dpi);
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

pub(super) fn scroll_position(position: i32, content_height: i32, viewport_height: i32) -> i32 {
    let max_position = content_height.saturating_sub(viewport_height.max(1)).max(0);
    position.clamp(0, max_position)
}

pub(super) fn wheel_scroll(remainder: i32, delta: i32) -> (i32, i32) {
    let total = remainder.saturating_add(delta);
    let notches = total / WHEEL_DELTA;
    (total % WHEEL_DELTA, notches.saturating_mul(-ROW_HEIGHT))
}

#[cfg(test)]
mod tests {
    use super::super::template::DIALOG_STYLE;
    use super::{
        dialog_dimensions, layout, row_ids, scale, scale_signed, scroll_position, unscale,
        viewport_rect, wheel_scroll, BUTTON_HEIGHT, BUTTON_WIDTH, CONTROL_HEIGHT, FOOTER_HEIGHT,
        HEADER_HEIGHT, LAYOUT_BUTTON_CANCEL_X, LAYOUT_BUTTON_SAVE_X, MAX_ROWS, ROW_HEIGHT,
        ROW_ID_BASE, ROW_ID_STRIDE, VIEWPORT_X,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        IDCANCEL, IDOK, WS_CAPTION, WS_POPUP, WS_SYSMENU,
    };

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
        assert_eq!(DIALOG_STYLE & WS_POPUP.0, 0);
        assert_eq!(DIALOG_STYLE & WS_CAPTION.0, WS_CAPTION.0);
        assert_eq!(DIALOG_STYLE & WS_SYSMENU.0, WS_SYSMENU.0);
        let geometry = layout(3);
        assert_eq!(
            geometry.height,
            HEADER_HEIGHT + 3 * ROW_HEIGHT + FOOTER_HEIGHT
        );
        assert_eq!(geometry.viewport_height, 3 * ROW_HEIGHT);
        assert_eq!(
            geometry.footer_row_y() + BUTTON_HEIGHT,
            geometry.height - 12
        );
        assert_eq!(
            LAYOUT_BUTTON_SAVE_X + BUTTON_WIDTH + 8,
            LAYOUT_BUTTON_CANCEL_X
        );
        assert!(LAYOUT_BUTTON_CANCEL_X + BUTTON_WIDTH <= geometry.width);
        for dpi in [96, 144, 192] {
            let viewport = viewport_rect(geometry, dpi);
            assert_eq!(viewport.left, scale(VIEWPORT_X, dpi));
            assert_eq!(viewport.top, scale(HEADER_HEIGHT, dpi));
            assert_eq!(
                viewport.bottom,
                scale(HEADER_HEIGHT, dpi) + scale(3 * ROW_HEIGHT, dpi)
            );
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
}
