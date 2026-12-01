#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DesktopInfo {
    pub guid: String,
    pub index: usize,
    pub name: String,
    pub color: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DesktopState {
    pub desktops: Vec<DesktopInfo>,
    pub active_index: Option<usize>,
}

impl DesktopState {
    pub fn active(&self) -> Option<&DesktopInfo> {
        self.desktops.get(self.active_index?)
    }
}
