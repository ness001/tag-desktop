use std::cell::Cell;
use std::io;
use std::sync::{Mutex, OnceLock};

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteObject,
            DrawTextW, Ellipse, EndPaint, GetMonitorInfoW, GetStockObject, InvalidateRect,
            MonitorFromPoint, RoundRect, SelectObject, SetBkMode, SetTextColor, SetWindowRgn,
            DT_END_ELLIPSIS, DT_SINGLELINE, DT_VCENTER, HBRUSH, HFONT, HPEN, MONITORINFO,
            MONITOR_DEFAULTTOPRIMARY, NULL_PEN, PS_SOLID, TRANSPARENT,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, IsWindowVisible,
                KillTimer, RegisterClassW, SetLayeredWindowAttributes, SetTimer, SetWindowPos,
                ShowWindow, HTTRANSPARENT, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE, SWP_NOMOVE,
                SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_NCHITTEST,
                WM_PAINT, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
};

const WIDTH: i32 = 360;
const HEIGHT: i32 = 68;
const FONT_SIZE: i32 = 22;
const MARGIN: i32 = 18;
const AUTO_HIDE_TIMER: usize = 1;
const AUTO_HIDE_MS: u32 = 1_200;

#[derive(Clone, Default)]
struct Content {
    name: String,
    index: usize,
    color: String,
    pinned: bool,
    position: String,
}

struct GdiResources {
    background: HBRUSH,
    accent: HBRUSH,
    border: HPEN,
    font: HFONT,
    font_height: i32,
    color: String,
}

unsafe impl Send for GdiResources {}

static CONTENT: OnceLock<Mutex<Content>> = OnceLock::new();
static RESOURCES: OnceLock<Mutex<Option<GdiResources>>> = OnceLock::new();
thread_local! {
    static LAYOUT_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

pub struct OverlayWindow {
    hwnd: HWND,
}

impl OverlayWindow {
    pub fn create() -> io::Result<Self> {
        unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            match msg {
                WM_PAINT => {
                    paint(hwnd);
                    LRESULT(0)
                }
                WM_TIMER if wp.0 == AUTO_HIDE_TIMER => {
                    let _ = KillTimer(hwnd, AUTO_HIDE_TIMER);
                    let pinned = CONTENT
                        .get()
                        .and_then(|state| state.lock().ok().map(|state| state.pinned))
                        .unwrap_or(false);
                    if !pinned {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                    LRESULT(0)
                }
                WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                    if IsWindowVisible(hwnd).as_bool() {
                        if let Err(error) = layout_window(hwnd, false) {
                            eprintln!("Overlay layout: {error}");
                        }
                    }
                    LRESULT(0)
                }
                WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
                _ => DefWindowProcW(hwnd, msg, wp, lp),
            }
        }

        let class: Vec<u16> = "TagDesktopOverlayWindow\0".encode_utf16().collect();
        let instance = unsafe { GetModuleHandleW(None) }.map_err(to_io)?;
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
                WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_TRANSPARENT
                    | WS_EX_LAYERED,
                PCWSTR(class.as_ptr()),
                PCWSTR(class.as_ptr()),
                WS_POPUP,
                0,
                0,
                WIDTH,
                HEIGHT,
                HWND::default(),
                None,
                instance,
                None,
            )
        }
        .map_err(to_io)?;
        unsafe {
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 245, LWA_ALPHA).map_err(to_io)?;
        }

        CONTENT.get_or_init(|| Mutex::new(Content::default()));
        let resources = RESOURCES.get_or_init(|| Mutex::new(None));
        let mut resources = resources
            .lock()
            .map_err(|error| io::Error::other(error.to_string()))?;
        if resources.is_none() {
            let font_height = font_height(unsafe { GetDpiForWindow(hwnd) }.max(1), HEIGHT);
            let font = create_font(font_height)?;
            *resources = Some(unsafe {
                GdiResources {
                    background: CreateSolidBrush(COLORREF(0x0024_1E1E)),
                    accent: CreateSolidBrush(rgb(0x25, 0x63, 0xEB)),
                    border: CreatePen(PS_SOLID, 1, COLORREF(0x0032_323C)),
                    font,
                    font_height,
                    color: "#2563EB".into(),
                }
            });
        }
        drop(resources);
        Ok(Self { hwnd })
    }

    pub fn update(
        &mut self,
        name: Option<&str>,
        index: Option<usize>,
        color: Option<&str>,
        visible: bool,
        pinned: bool,
        position: &str,
    ) -> io::Result<()> {
        if let Some(content) = CONTENT.get() {
            let mut content = content
                .lock()
                .map_err(|error| io::Error::other(error.to_string()))?;
            content.name = name.unwrap_or_default().to_owned();
            content.index = index.unwrap_or_default();
            content.color = color.unwrap_or("#2563EB").to_owned();
            content.pinned = pinned;
            content.position = position.to_owned();
        }
        if !visible || name.is_none() {
            unsafe {
                let _ = KillTimer(self.hwnd, AUTO_HIDE_TIMER);
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            return Ok(());
        }

        if let (Some(resources), Some(color)) = (RESOURCES.get(), color) {
            let mut resources = resources
                .lock()
                .map_err(|error| io::Error::other(error.to_string()))?;
            if let Some(resources) = resources.as_mut() {
                if !resources.color.eq_ignore_ascii_case(color) {
                    let (r, g, b) = parse_color(color).unwrap_or((37, 99, 235));
                    let accent = unsafe { CreateSolidBrush(rgb(r, g, b)) };
                    let old = std::mem::replace(&mut resources.accent, accent);
                    resources.color = color.to_owned();
                    unsafe {
                        let _ = DeleteObject(old);
                    }
                }
            }
        }

        layout_window(self.hwnd, true)?;
        unsafe {
            let _ = KillTimer(self.hwnd, AUTO_HIDE_TIMER);
            if !pinned && SetTimer(self.hwnd, AUTO_HIDE_TIMER, AUTO_HIDE_MS, None) == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
}

fn scaled(value: i32, dpi: u32) -> i32 {
    ((value as i64 * dpi.max(1) as i64 + 48) / 96).clamp(0, i32::MAX as i64) as i32
}

fn corner_radius(width: i32, height: i32, dpi: u32) -> i32 {
    scaled(10, dpi).min(width.max(0) / 2).min(height.max(0) / 2)
}

fn apply_window_region(hwnd: HWND, dpi: u32) -> io::Result<()> {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) }.map_err(to_io)?;
    let width = (client.right - client.left).max(0);
    let height = (client.bottom - client.top).max(0);
    let diameter = corner_radius(width, height, dpi) * 2;
    let region = unsafe { CreateRoundRectRgn(0, 0, width + 1, height + 1, diameter, diameter) };
    if region.0.is_null() {
        return Err(io::Error::last_os_error());
    }
    if unsafe { SetWindowRgn(hwnd, region, true) } == 0 {
        let error = io::Error::last_os_error();
        unsafe {
            let _ = DeleteObject(region);
        }
        return Err(error);
    }
    Ok(())
}

fn primary_work_area() -> io::Result<RECT> {
    let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return Err(io::Error::last_os_error());
    }
    Ok(info.rcWork)
}

fn overlay_rect(work: RECT, dpi: u32, position: &str) -> RECT {
    let work_width = (work.right - work.left).max(0);
    let work_height = (work.bottom - work.top).max(0);
    let margin_x = scaled(MARGIN, dpi).min(work_width / 4);
    let margin_y = scaled(MARGIN, dpi).min(work_height / 4);
    let width = scaled(WIDTH, dpi).min((work_width - 2 * margin_x).max(1));
    let height = scaled(HEIGHT, dpi).min((work_height - 2 * margin_y).max(1));
    let (left, top) = if position == "center" {
        (
            work.left + (work_width - width).max(0) / 2,
            work.top + (work_height - height).max(0) / 2,
        )
    } else {
        let left = if position.ends_with("left") {
            work.left + margin_x
        } else {
            work.right - margin_x - width
        };
        let top = if position.starts_with("top") {
            work.top + margin_y
        } else {
            work.bottom - margin_y - height
        };
        (left, top)
    };
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

fn text_bounds(width: i32, height: i32, dpi: u32) -> RECT {
    let width = width.max(0);
    let right = (width - scaled(16, dpi).min(width / 4)).max(0);
    let left = scaled(46, dpi).min(right);
    RECT {
        left,
        top: 0,
        right,
        bottom: height.max(0),
    }
}

fn font_height(dpi: u32, available_height: i32) -> i32 {
    scaled(FONT_SIZE, dpi)
        .min((available_height.max(1) * 2 / 3).max(1))
        .max(1)
}

fn create_font(height: i32) -> io::Result<HFONT> {
    let name: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    let font = unsafe {
        CreateFontW(
            -height.max(1),
            0,
            0,
            0,
            600,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            PCWSTR(name.as_ptr()),
        )
    };
    if font.0.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(font)
    }
}

fn ensure_font(height: i32) -> io::Result<()> {
    let Some(resources) = RESOURCES.get() else {
        return Ok(());
    };
    let mut resources = resources
        .lock()
        .map_err(|error| io::Error::other(error.to_string()))?;
    if let Some(resources) = resources.as_mut() {
        if resources.font_height != height {
            let font = create_font(height)?;
            let old = std::mem::replace(&mut resources.font, font);
            resources.font_height = height;
            unsafe {
                let _ = DeleteObject(old);
            }
        }
    }
    Ok(())
}

fn layout_window(hwnd: HWND, show: bool) -> io::Result<()> {
    LAYOUT_ACTIVE.with(|active| {
        if active.replace(true) {
            return Ok(());
        }
        let result = (|| {
            let position = CONTENT
                .get()
                .and_then(|state| state.lock().ok().map(|state| state.position.clone()))
                .unwrap_or_default();
            let work = primary_work_area()?;
            if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
                unsafe {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        work.left,
                        work.top,
                        1,
                        1,
                        SWP_NOACTIVATE,
                    )
                }
                .map_err(to_io)?;
            }
            let dpi = unsafe { GetDpiForWindow(hwnd) }.max(1);
            let rect = overlay_rect(work, dpi, &position);
            ensure_font(font_height(dpi, rect.bottom - rect.top))?;
            unsafe {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOACTIVATE,
                )
            }
            .map_err(to_io)?;
            let actual_dpi = unsafe { GetDpiForWindow(hwnd) }.max(1);
            if actual_dpi != dpi {
                let rect = overlay_rect(work, actual_dpi, &position);
                unsafe {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOACTIVATE,
                    )
                }
                .map_err(to_io)?;
            }
            let final_rect = overlay_rect(work, actual_dpi, &position);
            ensure_font(font_height(actual_dpi, final_rect.bottom - final_rect.top))?;
            apply_window_region(hwnd, actual_dpi)?;
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
                if show {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                    )
                    .map_err(to_io)?;
                }
            }
            Ok(())
        })();
        if result.is_err() {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        active.set(false);
        result
    })
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, AUTO_HIDE_TIMER);
            let _ = DestroyWindow(self.hwnd);
        }
        if let Some(resources) = RESOURCES.get() {
            if let Ok(mut resources) = resources.lock() {
                if let Some(resources) = resources.take() {
                    unsafe {
                        let _ = DeleteObject(resources.background);
                        let _ = DeleteObject(resources.accent);
                        let _ = DeleteObject(resources.border);
                        let _ = DeleteObject(resources.font);
                    }
                }
            }
        }
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let content = CONTENT
        .get()
        .and_then(|state| state.lock().ok().map(|state| state.clone()))
        .unwrap_or_default();
    let Some(resources) = RESOURCES.get().and_then(|resources| resources.lock().ok()) else {
        let _ = EndPaint(hwnd, &ps);
        return;
    };
    let Some(resources) = resources.as_ref() else {
        let _ = EndPaint(hwnd, &ps);
        return;
    };

    let dpi = GetDpiForWindow(hwnd).max(1);
    let mut client = RECT::default();
    let _ = GetClientRect(hwnd, &mut client);
    let width = (client.right - client.left).max(0);
    let height = (client.bottom - client.top).max(0);
    let old_brush = SelectObject(hdc, resources.background);
    let old_pen = SelectObject(hdc, resources.border);
    let radius = corner_radius(width, height, dpi);
    let _ = RoundRect(hdc, 0, 0, width, height, radius * 2, radius * 2);

    let old_accent_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
    let old_accent_brush = SelectObject(hdc, resources.accent);
    let bounds = text_bounds(width, height, dpi);
    let dot = scaled(14, dpi)
        .min(width / 4)
        .min(height / 2)
        .min(bounds.left / 2);
    let left = scaled(18, dpi).min(bounds.left.saturating_sub(dot));
    let center_y = height / 2;
    let _ = Ellipse(
        hdc,
        left,
        center_y - dot / 2,
        left + dot,
        center_y + dot / 2,
    );
    let _ = SelectObject(hdc, old_accent_brush);
    let _ = SelectObject(hdc, old_accent_pen);

    let old_font = SelectObject(hdc, resources.font);
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, COLORREF(0x00F8_FAFD));
    let label = if content.name.trim().is_empty() {
        format!("Desktop {}", content.index + 1)
    } else {
        content.name
    };
    let mut text: Vec<u16> = label.encode_utf16().collect();
    let mut bounds = bounds;
    let _ = DrawTextW(
        hdc,
        &mut text,
        &mut bounds,
        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );
    let _ = SelectObject(hdc, old_font);
    let _ = SelectObject(hdc, old_brush);
    let _ = SelectObject(hdc, old_pen);
    let _ = EndPaint(hwnd, &ps);
}

fn parse_color(value: &str) -> Option<(u8, u8, u8)> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    Some(((value >> 16) as u8, (value >> 8) as u8, value as u8))
}

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | ((g as u32) << 8) | ((b as u32) << 16))
}

fn to_io(error: windows::core::Error) -> io::Error {
    io::Error::other(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::{corner_radius, font_height, overlay_rect, scaled, text_bounds};
    use windows::Win32::Foundation::RECT;

    #[test]
    fn overlay_fits_each_corner_at_multiple_scales() {
        let work = RECT {
            left: -1920,
            top: -200,
            right: 0,
            bottom: 880,
        };
        for dpi in [96, 144, 192] {
            for corner in [
                "top-left",
                "top-right",
                "bottom-left",
                "bottom-right",
                "center",
            ] {
                let rect = overlay_rect(work, dpi, corner);
                assert!(rect.left >= work.left && rect.right <= work.right);
                assert!(rect.top >= work.top && rect.bottom <= work.bottom);
                assert_eq!(rect.right - rect.left, scaled(360, dpi));
                assert_eq!(rect.bottom - rect.top, scaled(68, dpi));
                if corner == "center" {
                    assert_eq!(
                        rect.left,
                        work.left + (work.right - work.left - scaled(360, dpi)) / 2
                    );
                    assert_eq!(
                        rect.top,
                        work.top + (work.bottom - work.top - scaled(68, dpi)) / 2
                    );
                } else if corner.ends_with("left") {
                    assert_eq!(rect.left, work.left + scaled(18, dpi));
                } else {
                    assert_eq!(rect.right, work.right - scaled(18, dpi));
                }
            }
        }
    }

    #[test]
    fn small_work_area_clamps_overlay_and_font() {
        let work = RECT {
            left: 20,
            top: 30,
            right: 100,
            bottom: 50,
        };
        for corner in [
            "top-left",
            "top-right",
            "bottom-left",
            "bottom-right",
            "center",
        ] {
            let rect = overlay_rect(work, 192, corner);
            assert!(rect.left >= work.left && rect.right <= work.right);
            assert!(rect.top >= work.top && rect.bottom <= work.bottom);
            assert!(font_height(192, rect.bottom - rect.top) <= rect.bottom - rect.top);
            let bounds = text_bounds(rect.right - rect.left, rect.bottom - rect.top, 192);
            assert!(bounds.left <= bounds.right);
            assert!(bounds.right <= rect.right - rect.left);
        }
    }

    #[test]
    fn corner_radius_scales_and_fits_the_window() {
        assert_eq!(corner_radius(360, 68, 96), 10);
        assert_eq!(corner_radius(540, 102, 144), 15);
        assert_eq!(corner_radius(720, 136, 192), 20);
        assert_eq!(corner_radius(8, 30, 192), 4);
        assert_eq!(corner_radius(30, 6, 192), 3);
        assert_eq!(corner_radius(0, 6, 192), 0);
    }

    #[test]
    fn font_size_scales_with_dpi_and_available_height() {
        assert_eq!(font_height(96, 68), 22);
        assert_eq!(font_height(144, 102), 33);
        assert_eq!(font_height(192, 136), 44);
        assert_eq!(font_height(192, 15), 10);
    }
}
