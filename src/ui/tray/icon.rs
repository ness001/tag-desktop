use windows::Win32::{
    Graphics::Gdi::{CreateBitmap, DeleteObject, HBITMAP},
    UI::{
        HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi},
        WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO, SM_CXSMICON},
    },
};

use crate::{
    desktop::model::DesktopState,
    i18n::{self, ResolvedLang},
    ui::icon_render,
};

pub(super) fn create_badge_icon(color: &str, label: &str) -> Result<HICON, String> {
    let dpi = unsafe { GetDpiForSystem() }.max(96);
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) }.clamp(16, 128) as u32;
    let rgba = icon_render::render_badge_at(color, label, size)?;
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

pub(super) fn tooltip(state: &DesktopState, lang: ResolvedLang) -> String {
    let s = i18n::strings(lang);
    state
        .active()
        .map(|desktop| {
            format!(
                "{} ({}/{})\n{}",
                desktop.name,
                desktop.index + 1,
                state.desktops.len(),
                s.tooltip_restore_hint
            )
        })
        .unwrap_or_else(|| s.tooltip_unavailable.into())
}

#[cfg(test)]
mod tests {
    use super::tooltip;
    use crate::{
        desktop::model::{DesktopInfo, DesktopState},
        i18n::ResolvedLang,
    };

    #[test]
    fn tooltip_uses_two_lines_without_version() {
        let state = DesktopState {
            desktops: vec![
                DesktopInfo {
                    guid: "{1}".into(),
                    index: 0,
                    name: "local".into(),
                    color: "#2563EB".into(),
                },
                DesktopInfo {
                    guid: "{2}".into(),
                    index: 1,
                    name: "work".into(),
                    color: "#059669".into(),
                },
            ],
            active_index: Some(0),
        };
        assert_eq!(
            tooltip(&state, ResolvedLang::En),
            "local (1/2)\nDouble-click to restore layout"
        );
        assert_eq!(
            tooltip(&state, ResolvedLang::ZhCn),
            "local (1/2)\n双击恢复布局"
        );
    }
}
