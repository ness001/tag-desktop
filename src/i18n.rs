use crate::config::Language;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResolvedLang {
    En,
    ZhCn,
}

pub struct Strings {
    pub app_name: &'static str,
    pub open_settings: &'static str,
    pub save_layout: &'static str,
    pub restore_layout: &'static str,
    pub tooltip_restore_hint: &'static str,
    pub layout_title: &'static str,
    pub layout_move_failed: &'static str,
    pub settings_group_desktops: &'static str,
    pub settings_group_display: &'static str,
    pub pin_overlay: &'static str,
    pub overlay_position: &'static str,
    pub pos_top_left: &'static str,
    pub pos_top_right: &'static str,
    pub pos_bottom_left: &'static str,
    pub pos_bottom_right: &'static str,
    pub pos_center: &'static str,
    pub badge_mode: &'static str,
    pub badge_number: &'static str,
    pub badge_initial: &'static str,
    pub language_menu: &'static str,
    pub lang_auto: &'static str,
    pub lang_en: &'static str,
    pub lang_zh_cn: &'static str,
    pub start_with_windows: &'static str,
    pub check_updates: &'static str,
    pub open_config: &'static str,
    pub reload_config: &'static str,
    pub exit: &'static str,
    pub tooltip_unavailable: &'static str,
    pub desktop_prefix: &'static str,
    pub dialog_title: &'static str,
    pub dialog_col_desktop: &'static str,
    pub dialog_col_name: &'static str,
    pub dialog_col_color: &'static str,
    pub dialog_pick: &'static str,
    pub dialog_save: &'static str,
    pub dialog_cancel: &'static str,
    pub dialog_invalid_title: &'static str,
    pub dialog_need_name: &'static str,
    pub dialog_bad_color: &'static str,
    pub update_title: &'static str,
    pub update_up_to_date: &'static str,
    pub update_available_prompt: &'static str,
    pub update_failed_prefix: &'static str,
}

static EN: Strings = Strings {
    app_name: "Tag Desktop",
    open_settings: "Settings...",
    save_layout: "Save Layout",
    restore_layout: "Restore Layout (double-click badge)",
    tooltip_restore_hint: "Double-click to restore layout",
    layout_title: "Tag Desktop Layout",
    layout_move_failed: "Some windows could not be moved on this Windows build:",
    settings_group_desktops: "Desktops",
    settings_group_display: "Display",
    pin_overlay: "Pin Overlay",
    overlay_position: "Overlay Position",
    pos_top_left: "Top Left",
    pos_top_right: "Top Right",
    pos_bottom_left: "Bottom Left",
    pos_bottom_right: "Bottom Right",
    pos_center: "Center",
    badge_mode: "Badge Mode",
    badge_number: "Desktop Number",
    badge_initial: "Name Initial",
    language_menu: "Language",
    lang_auto: "Auto (System)",
    lang_en: "English",
    lang_zh_cn: "简体中文",
    start_with_windows: "Start with Windows",
    check_updates: "Check for Updates...",
    open_config: "Open Config File",
    reload_config: "Reload Config",
    exit: "Exit",
    tooltip_unavailable: "Tag Desktop — Virtual Desktops unavailable",
    desktop_prefix: "Desktop",
    dialog_title: "Tag Desktop - Settings",
    dialog_col_desktop: "Desktop",
    dialog_col_name: "Name",
    dialog_col_color: "Color",
    dialog_pick: "Pick...",
    dialog_save: "Save",
    dialog_cancel: "Cancel",
    dialog_invalid_title: "Invalid desktop settings",
    dialog_need_name: "needs a name.",
    dialog_bad_color: "color must be #RRGGBB.",
    update_title: "Tag Desktop Update",
    update_up_to_date: "You are already running the latest version",
    update_available_prompt: "A new version is available. Download and install now?",
    update_failed_prefix: "Update failed:",
};

static ZH_CN: Strings = Strings {
    app_name: "Tag Desktop",
    open_settings: "设置...",
    save_layout: "保存布局",
    restore_layout: "恢复布局（双击图标）",
    tooltip_restore_hint: "双击恢复布局",
    layout_title: "Tag Desktop 窗口布局",
    layout_move_failed: "部分窗口在当前 Windows 版本上无法移动：",
    settings_group_desktops: "桌面",
    settings_group_display: "显示",
    pin_overlay: "固定浮层",
    overlay_position: "浮层位置",
    pos_top_left: "左上角",
    pos_top_right: "右上角",
    pos_bottom_left: "左下角",
    pos_bottom_right: "右下角",
    pos_center: "居中",
    badge_mode: "图标模式",
    badge_number: "桌面序号",
    badge_initial: "名称首字",
    language_menu: "语言 / Language",
    lang_auto: "跟随系统",
    lang_en: "English",
    lang_zh_cn: "简体中文",
    start_with_windows: "开机自启",
    check_updates: "检查更新...",
    open_config: "打开配置文件",
    reload_config: "重新加载配置",
    exit: "退出",
    tooltip_unavailable: "Tag Desktop — 虚拟桌面不可用",
    desktop_prefix: "桌面",
    dialog_title: "Tag Desktop - 设置",
    dialog_col_desktop: "桌面",
    dialog_col_name: "名称",
    dialog_col_color: "颜色",
    dialog_pick: "选色...",
    dialog_save: "保存",
    dialog_cancel: "取消",
    dialog_invalid_title: "桌面设置无效",
    dialog_need_name: "需要填写名称。",
    dialog_bad_color: "颜色格式必须为 #RRGGBB。",
    update_title: "Tag Desktop 更新",
    update_up_to_date: "当前已是最新版本",
    update_available_prompt: "发现新版本，是否立即下载并安装？",
    update_failed_prefix: "更新失败：",
};

pub fn resolve_language(language: Language) -> ResolvedLang {
    match language {
        Language::En => ResolvedLang::En,
        Language::ZhCn => ResolvedLang::ZhCn,
        Language::Auto => {
            if crate::win32::is_system_chinese() {
                ResolvedLang::ZhCn
            } else {
                ResolvedLang::En
            }
        }
    }
}

pub fn strings(lang: ResolvedLang) -> &'static Strings {
    match lang {
        ResolvedLang::En => &EN,
        ResolvedLang::ZhCn => &ZH_CN,
    }
}

#[cfg(test)]
mod tests {
    use super::{resolve_language, strings, ResolvedLang};
    use crate::config::Language;

    #[test]
    fn explicit_languages_resolve_directly() {
        assert_eq!(resolve_language(Language::En), ResolvedLang::En);
        assert_eq!(resolve_language(Language::ZhCn), ResolvedLang::ZhCn);
        assert_eq!(strings(ResolvedLang::En).exit, "Exit");
        assert_eq!(strings(ResolvedLang::ZhCn).exit, "退出");
    }
}
