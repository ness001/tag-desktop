use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::PathBuf,
};

const PALETTE: [&str; 8] = [
    "#2563EB", "#059669", "#D97706", "#E11D48", "#7C3AED", "#0891B2", "#DB2777", "#4F46E5",
];

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BadgeMode {
    #[default]
    Index,
    Initial,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Language {
    #[default]
    Auto,
    En,
    ZhCn,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OverlayPosition {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    #[default]
    Center,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct SavedWindow {
    pub exe: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_contains: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct DesktopPreference {
    pub name: String,
    pub color: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<SavedWindow>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Settings {
    pub badge_mode: BadgeMode,
    pub keep_overlay: bool,
    pub overlay_position: OverlayPosition,
    pub language: Language,
    pub start_with_windows: bool,
    #[serde(default = "default_true")]
    pub auto_assign_windows: bool,
    pub desktops: BTreeMap<String, DesktopPreference>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            badge_mode: BadgeMode::Index,
            keep_overlay: false,
            overlay_position: OverlayPosition::Center,
            language: Language::Auto,
            start_with_windows: false,
            auto_assign_windows: true,
            desktops: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub fn ensure_desktop(&mut self, guid: &str, fallback_name: &str) -> DesktopPreference {
        self.ensure_desktop_avoiding(guid, fallback_name, &BTreeSet::new())
    }

    pub fn ensure_desktop_avoiding(
        &mut self,
        guid: &str,
        fallback_name: &str,
        unavailable_colors: &BTreeSet<String>,
    ) -> DesktopPreference {
        let preference = self.desktops.entry(guid.to_owned()).or_default();
        if preference.name.trim().is_empty() {
            preference.name = fallback_name.trim().to_owned();
        } else {
            preference.name = preference.name.trim().to_owned();
        }

        preference.color = normalize_color(&preference.color)
            .ok()
            .filter(|color| !unavailable_colors.contains(color))
            .unwrap_or_else(|| available_color(guid, unavailable_colors));
        preference.clone()
    }

    pub fn retain_desktops(&mut self, active_guids: &[String]) -> bool {
        let before = self.desktops.len();
        self.desktops
            .retain(|guid, _| active_guids.iter().any(|active| active == guid));
        self.desktops.len() != before
    }

    pub fn set_desktops(&mut self, edits: &[(String, String, String)]) -> io::Result<()> {
        let mut validated = Vec::with_capacity(edits.len());
        let mut seen = std::collections::BTreeSet::new();
        for (guid, name, color) in edits {
            if !seen.insert(guid) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("duplicate desktop GUID: {guid}"),
                ));
            }
            let name = name.trim();
            if name.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("desktop {guid} name cannot be empty"),
                ));
            }
            let existing_windows = self
                .desktops
                .get(guid)
                .map(|pref| pref.windows.clone())
                .unwrap_or_default();
            validated.push((
                guid.clone(),
                DesktopPreference {
                    name: name.to_owned(),
                    color: normalize_color(color)?,
                    windows: existing_windows,
                },
            ));
        }
        for (guid, preference) in validated {
            self.desktops.insert(guid, preference);
        }
        Ok(())
    }

    pub fn set_desktop_windows(&mut self, layouts: &BTreeMap<String, Vec<SavedWindow>>) {
        for (guid, pref) in &mut self.desktops {
            pref.windows = layouts.get(guid).cloned().unwrap_or_default();
        }
    }
}

pub struct SettingsStore {
    path: PathBuf,
}
impl SettingsStore {
    pub fn new() -> io::Result<Self> {
        let base = dirs::config_dir()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA is not available"))?;
        Ok(Self {
            path: base.join("tag-desktop").join("config.toml"),
        })
    }
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
    pub fn load_with_autostart_default(&self, autostart_default: bool) -> io::Result<Settings> {
        if !self.path.exists() {
            let settings = Settings {
                start_with_windows: autostart_default,
                ..Settings::default()
            };
            self.save(&settings)?;
            return Ok(settings);
        }

        let text = fs::read_to_string(&self.path)?;
        match decode_settings(&text, autostart_default) {
            Ok((settings, migrated)) => {
                if migrated {
                    self.save(&settings)?;
                }
                Ok(settings)
            }
            Err(_error) if !is_valid_toml(&text) => {
                let backup = self.path.with_extension("toml.broken");
                fs::rename(&self.path, backup)?;
                let settings = Settings {
                    start_with_windows: autostart_default,
                    ..Settings::default()
                };
                self.save(&settings)?;
                Ok(settings)
            }
            Err(error) => Err(io::Error::other(format!(
                "could not decode settings without losing user values: {error}"
            ))),
        }
    }
    pub fn save(&self, settings: &Settings) -> io::Result<()> {
        let parent = self
            .path
            .parent()
            .ok_or_else(|| io::Error::other("config path has no parent"))?;
        fs::create_dir_all(parent)?;
        let text = toml::to_string_pretty(settings).map_err(io::Error::other)?;
        let tmp = self.path.with_extension("toml.tmp");
        fs::write(&tmp, text)?;
        fs::rename(tmp, &self.path)
    }
}

fn decode_settings(text: &str, autostart_default: bool) -> io::Result<(Settings, bool)> {
    let mut document: toml::Value = toml::from_str(text).map_err(io::Error::other)?;
    let table = document
        .as_table_mut()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "settings must be a table"))?;
    let mut migrated = false;

    let has_autostart = table.contains_key("start_with_windows");
    migrated |= !has_autostart;
    sanitize_enum(
        table,
        "badge_mode",
        &["index", "initial"],
        "index",
        &mut migrated,
    );
    sanitize_enum(
        table,
        "overlay_position",
        &[
            "top-left",
            "top-right",
            "bottom-left",
            "bottom-right",
            "center",
        ],
        "center",
        &mut migrated,
    );
    sanitize_enum(
        table,
        "language",
        &["auto", "en", "zh-cn"],
        "auto",
        &mut migrated,
    );
    sanitize_bool(table, "keep_overlay", false, &mut migrated);
    sanitize_bool(table, "auto_assign_windows", true, &mut migrated);
    if !has_autostart || !table["start_with_windows"].is_bool() {
        table.insert(
            "start_with_windows".into(),
            toml::Value::Boolean(autostart_default),
        );
        migrated = true;
    }
    sanitize_desktops(table, &mut migrated);

    let settings: Settings = document.try_into().map_err(io::Error::other)?;
    Ok((settings, migrated))
}

fn sanitize_enum(
    table: &mut toml::map::Map<String, toml::Value>,
    key: &str,
    allowed: &[&str],
    fallback: &str,
    migrated: &mut bool,
) {
    if table
        .get(key)
        .is_some_and(|value| value.as_str().is_none_or(|value| !allowed.contains(&value)))
    {
        table.insert(key.to_owned(), toml::Value::String(fallback.to_owned()));
        *migrated = true;
    }
}

fn sanitize_bool(
    table: &mut toml::map::Map<String, toml::Value>,
    key: &str,
    fallback: bool,
    migrated: &mut bool,
) {
    if table.get(key).is_some_and(|value| !value.is_bool()) {
        table.insert(key.to_owned(), toml::Value::Boolean(fallback));
        *migrated = true;
    }
}

fn sanitize_desktops(table: &mut toml::map::Map<String, toml::Value>, migrated: &mut bool) {
    let Some(value) = table.get_mut("desktops") else {
        return;
    };
    let Some(desktops) = value.as_table_mut() else {
        table.remove("desktops");
        *migrated = true;
        return;
    };
    desktops.retain(|_, preference| {
        let Some(preference) = preference.as_table_mut() else {
            *migrated = true;
            return false;
        };
        for key in ["name", "color"] {
            if preference.get(key).is_some_and(|field| !field.is_str()) {
                preference.remove(key);
                *migrated = true;
            }
        }
        sanitize_windows(preference, migrated);
        true
    });
}

fn sanitize_windows(preference: &mut toml::map::Map<String, toml::Value>, migrated: &mut bool) {
    let Some(value) = preference.get_mut("windows") else {
        return;
    };
    let Some(windows) = value.as_array_mut() else {
        preference.remove("windows");
        *migrated = true;
        return;
    };
    windows.retain_mut(|entry| {
        let Some(table) = entry.as_table_mut() else {
            *migrated = true;
            return false;
        };
        let valid_exe = table
            .get("exe")
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.trim().is_empty());
        if !valid_exe {
            *migrated = true;
            return false;
        }
        if table
            .get("title_contains")
            .is_some_and(|v| v.as_str().is_none_or(|s| s.trim().is_empty()))
        {
            table.remove("title_contains");
            *migrated = true;
        }
        true
    });
}

fn is_valid_toml(text: &str) -> bool {
    toml::from_str::<toml::Value>(text).is_ok()
}

pub fn normalize_color(value: &str) -> io::Result<String> {
    let raw = value.trim().strip_prefix('#').unwrap_or(value.trim());
    if raw.len() != 6 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "color must be #RRGGBB",
        ));
    }
    Ok(format!(
        "#{:06X}",
        u32::from_str_radix(raw, 16).map_err(io::Error::other)?
    ))
}

fn available_color(guid: &str, unavailable_colors: &BTreeSet<String>) -> String {
    let start = stable_hash(guid) as usize % PALETTE.len();
    if let Some(color) = (0..PALETTE.len())
        .map(|offset| PALETTE[(start + offset) % PALETTE.len()])
        .find(|color| !unavailable_colors.contains(*color))
    {
        return color.to_owned();
    }

    let mut candidate = stable_hash(guid);
    loop {
        let color = format!("#{:06X}", candidate & 0x00FF_FFFF);
        if !unavailable_colors.contains(&color) {
            return color;
        }
        candidate = candidate.wrapping_add(1);
    }
}

fn stable_hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

#[cfg(test)]
mod tests {
    use super::{
        decode_settings, normalize_color, BadgeMode, DesktopPreference, SavedWindow, Settings,
    };
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn normalizes_color() {
        assert_eq!(normalize_color(" 1a2b3c ").unwrap(), "#1A2B3C");
    }

    #[test]
    fn assigns_repeatable_color_and_fallback_name() {
        let mut settings = Settings::default();
        let first = settings.ensure_desktop("{ID}", "Desktop 1");
        let second = settings.ensure_desktop("{ID}", "Desktop 2");
        assert_eq!(first, second);
        assert_eq!(second.name, "Desktop 1");
        assert!(!second.color.is_empty());
    }

    #[test]
    fn avoids_unavailable_palette_colors_deterministically() {
        let mut settings = Settings::default();
        let first = settings.ensure_desktop("{A}", "Desktop 1");
        let unavailable = BTreeSet::from([first.color.clone()]);
        let second = settings.ensure_desktop_avoiding("{B}", "Desktop 2", &unavailable);
        assert_ne!(first.color, second.color);

        let mut repeated = Settings::default();
        let repeated_second = repeated.ensure_desktop_avoiding("{B}", "Desktop 2", &unavailable);
        assert_eq!(second.color, repeated_second.color);
    }

    #[test]
    fn generates_unique_fallback_when_palette_is_exhausted() {
        let unavailable = BTreeSet::from_iter(super::PALETTE.map(str::to_owned));
        let mut settings = Settings::default();
        let preference = settings.ensure_desktop_avoiding("{ID}", "Desktop", &unavailable);
        assert!(!unavailable.contains(&preference.color));
        assert!(super::PALETTE
            .iter()
            .all(|color| *color != preference.color));
    }

    #[test]
    fn configured_name_wins_over_registry_name() {
        let mut settings = Settings::default();
        settings.desktops.insert(
            "{ID}".into(),
            DesktopPreference {
                name: "From config".into(),
                color: "#123456".into(),
                windows: Vec::new(),
            },
        );
        assert_eq!(
            settings.ensure_desktop("{ID}", "From registry").name,
            "From config"
        );
    }

    #[test]
    fn invalid_enum_does_not_discard_other_preferences() {
        let (settings, migrated) = decode_settings(
            r##"badge_mode = "not-a-mode"
keep_overlay = true
overlay_position = "top-left"
start_with_windows = true"##,
            false,
        )
        .unwrap();
        assert!(migrated);
        assert_eq!(settings.badge_mode, BadgeMode::Index);
        assert!(settings.keep_overlay);
        assert_eq!(settings.overlay_position, super::OverlayPosition::TopLeft);
        assert!(settings.start_with_windows);
    }

    #[test]
    fn malformed_fields_are_replaced_without_losing_valid_values() {
        let (settings, migrated) = decode_settings(
            r##"badge_mode = "initial"
keep_overlay = "invalid"
start_with_windows = false"##,
            true,
        )
        .unwrap();
        assert!(migrated);
        assert_eq!(settings.badge_mode, BadgeMode::Initial);
        assert!(!settings.keep_overlay);
        assert!(!settings.start_with_windows);
    }

    #[test]
    fn retain_desktops_removes_deleted_desktops_and_keeps_active_ones() {
        let mut settings = Settings::default();
        settings
            .set_desktops(&[
                ("{A}".into(), "Work".into(), "#112233".into()),
                ("{B}".into(), "Deleted".into(), "#445566".into()),
                ("{C}".into(), "Personal".into(), "#778899".into()),
            ])
            .unwrap();

        assert!(settings.retain_desktops(&["{A}".into(), "{C}".into()]));
        assert_eq!(settings.desktops.len(), 2);
        assert!(settings.desktops.contains_key("{A}"));
        assert!(!settings.desktops.contains_key("{B}"));
        assert!(settings.desktops.contains_key("{C}"));
        assert!(!settings.retain_desktops(&["{A}".into(), "{C}".into()]));
    }

    #[test]
    fn batch_updates_are_atomic_when_a_later_color_is_invalid() {
        let mut settings = Settings::default();
        settings.desktops.insert(
            "{A}".into(),
            DesktopPreference {
                name: "Before A".into(),
                color: "#010203".into(),
                windows: Vec::new(),
            },
        );
        settings.desktops.insert(
            "{B}".into(),
            DesktopPreference {
                name: "Before B".into(),
                color: "#040506".into(),
                windows: Vec::new(),
            },
        );
        let before = settings.clone();
        let result = settings.set_desktops(&[
            ("{A}".into(), "After A".into(), "#AABBCC".into()),
            ("{B}".into(), "After B".into(), "invalid".into()),
        ]);
        assert!(result.is_err());
        assert_eq!(settings, before);
    }

    #[test]
    fn batch_updates_reject_duplicate_guids_without_mutation() {
        let mut settings = Settings::default();
        let before = settings.clone();
        let result = settings.set_desktops(&[
            ("{A}".into(), "One".into(), "#010203".into()),
            ("{A}".into(), "Two".into(), "#040506".into()),
        ]);
        assert!(result.is_err());
        assert_eq!(settings, before);
    }

    #[test]
    fn batch_updates_every_desktop_by_guid() {
        let mut settings = Settings::default();
        settings
            .set_desktops(&[
                ("{B}".into(), "Second".into(), "#abcdef".into()),
                ("{A}".into(), "First".into(), "#123456".into()),
            ])
            .unwrap();
        assert_eq!(settings.desktops["{A}"].name, "First");
        assert_eq!(settings.desktops["{A}"].color, "#123456");
        assert_eq!(settings.desktops["{B}"].name, "Second");
        assert_eq!(settings.desktops["{B}"].color, "#ABCDEF");
    }

    #[test]
    fn serializes_name_and_color_together() {
        let mut settings = Settings::default();
        settings
            .set_desktops(&[("{ID}".into(), "Work".into(), "#123abc".into())])
            .unwrap();
        let text = toml::to_string_pretty(&settings).unwrap();
        assert!(text.contains("[desktops.\"{ID}\"]"));
        assert!(text.contains("name = \"Work\""));
        assert!(text.contains("color = \"#123ABC\""));
        assert!(!text.contains("desktop_colors"));
        let (round_trip, _) = decode_settings(&text, false).unwrap();
        assert_eq!(round_trip.desktops, settings.desktops);
    }

    #[test]
    fn preserves_explicit_false_and_migrates_missing_autostart() {
        let (explicit, migrated) = decode_settings("start_with_windows = false", true).unwrap();
        assert!(!migrated);
        assert!(!explicit.start_with_windows);

        let (legacy, migrated) = decode_settings("keep_overlay = true", true).unwrap();
        assert!(migrated);
        assert!(legacy.start_with_windows);
    }

    #[test]
    fn settings_selections_serialize_and_round_trip() {
        let (mut settings, _) = decode_settings("", false).unwrap();
        settings.badge_mode = BadgeMode::Initial;
        settings.overlay_position = super::OverlayPosition::Center;
        let text = toml::to_string_pretty(&settings).unwrap();
        let (round_trip, _) = decode_settings(&text, false).unwrap();
        assert_eq!(round_trip.badge_mode, BadgeMode::Initial);
        assert_eq!(round_trip.overlay_position, super::OverlayPosition::Center);
    }

    #[test]
    fn set_desktops_preserves_saved_windows() {
        let mut settings = Settings::default();
        settings
            .set_desktops(&[("{A}".into(), "Work".into(), "#112233".into())])
            .unwrap();
        let saved = vec![
            SavedWindow {
                exe: "code.exe".into(),
                title_contains: Some("tag-desktop".into()),
            },
            SavedWindow {
                exe: "WindowsTerminal.exe".into(),
                title_contains: None,
            },
        ];
        settings.set_desktop_windows(&BTreeMap::from([("{A}".into(), saved.clone())]));

        settings
            .set_desktops(&[("{A}".into(), "Focus".into(), "#445566".into())])
            .unwrap();
        assert_eq!(settings.desktops["{A}"].name, "Focus");
        assert_eq!(settings.desktops["{A}"].color, "#445566");
        assert_eq!(settings.desktops["{A}"].windows, saved);
    }

    #[test]
    fn saved_windows_serialize_and_omit_empty_fields() {
        let mut settings = Settings::default();
        settings
            .set_desktops(&[("{A}".into(), "Work".into(), "#112233".into())])
            .unwrap();
        let empty_text = toml::to_string_pretty(&settings).unwrap();
        assert!(!empty_text.contains(".windows]]"));
        assert!(!empty_text.contains("\nwindows ="));

        settings.set_desktop_windows(&BTreeMap::from([(
            "{A}".into(),
            vec![
                SavedWindow {
                    exe: "code.exe".into(),
                    title_contains: Some("tag-desktop".into()),
                },
                SavedWindow {
                    exe: "notepad.exe".into(),
                    title_contains: None,
                },
            ],
        )]));
        let text = toml::to_string_pretty(&settings).unwrap();
        assert!(text.contains("[[desktops.\"{A}\".windows]]"));
        assert!(text.contains("exe = \"code.exe\""));
        assert!(text.contains("title_contains = \"tag-desktop\""));
        assert!(text.contains("exe = \"notepad.exe\""));
        let (round_trip, migrated) = decode_settings(&text, false).unwrap();
        assert!(!migrated);
        assert_eq!(
            round_trip.desktops["{A}"].windows,
            settings.desktops["{A}"].windows
        );
    }

    #[test]
    fn sanitize_desktops_drops_malformed_windows_only() {
        let raw = r##"
start_with_windows = false

[desktops."{A}"]
name = "Work"
color = "#112233"

[[desktops."{A}".windows]]
exe = "code.exe"
title_contains = "project"

[[desktops."{A}".windows]]
exe = ""

[[desktops."{A}".windows]]
exe = "chrome.exe"
title_contains = 123

[[desktops."{A}".windows]]
title_contains = "missing exe"
"##;
        let (settings, migrated) = decode_settings(raw, false).unwrap();
        assert!(migrated);
        assert_eq!(settings.desktops["{A}"].name, "Work");
        assert_eq!(settings.desktops["{A}"].color, "#112233");
        assert_eq!(
            settings.desktops["{A}"].windows,
            vec![
                SavedWindow {
                    exe: "code.exe".into(),
                    title_contains: Some("project".into()),
                },
                SavedWindow {
                    exe: "chrome.exe".into(),
                    title_contains: None,
                },
            ]
        );
    }
}
