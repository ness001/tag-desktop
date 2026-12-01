use crate::desktop::model::DesktopInfo;

/// Overlay visibility and display data; window ownership is provided by the Win32 adapter.
#[derive(Clone, Debug, Default)]
pub struct OverlayState {
    pub visible: bool,
    pub desktop: Option<DesktopInfo>,
}

impl OverlayState {
    pub fn update(&mut self, desktop: DesktopInfo, visible: bool) {
        self.desktop = Some(desktop);
        self.visible = visible;
    }
}
