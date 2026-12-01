use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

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
pub enum OverlayPosition {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct DesktopPreference {
    pub name: String,
    pub color: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Settings {
    pub badge_mode: BadgeMode,
    pub show_overlay: bool,
    pub overlay_position: OverlayPosition,
    pub start_with_windows: bool,
    pub desktops: BTreeMap<String, DesktopPreference>,
    #[serde(skip_serializing)]
    desktop_colors: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            badge_mode: BadgeMode::Index,
            show_overlay: false,
            overlay_position: OverlayPosition::BottomRight,
            start_with_windows: false,
            desktops: BTreeMap::new(),
            desktop_colors: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub fn ensure_desktop(&mut self, guid: &str, fallback_name: &str) -> DesktopPreference {
        let preference = self.desktops.entry(guid.to_owned()).or_default();
        if preference.name.trim().is_empty() {
            preference.name = fallback_name.trim().to_owned();
        } else {
            preference.name = preference.name.trim().to_owned();
        }

        preference.color = normalize_color(&preference.color)
            .unwrap_or_else(|_| PALETTE[stable_hash(guid) as usize % PALETTE.len()].to_owned());
        preference.clone()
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
            validated.push((
                guid.clone(),
                DesktopPreference {
                    name: name.to_owned(),
                    color: normalize_color(color)?,
                },
            ));
        }
        for (guid, preference) in validated {
            self.desktops.insert(guid, preference);
        }
        Ok(())
    }

    fn migrate_legacy_colors(&mut self) -> bool {
        if self.desktop_colors.is_empty() {
            return false;
        }
        for (guid, legacy_color) in std::mem::take(&mut self.desktop_colors) {
            let preference = self.desktops.entry(guid).or_default();
            if let Ok(color) = normalize_color(&preference.color) {
                preference.color = color;
            } else if let Ok(color) = normalize_color(&legacy_color) {
                preference.color = color;
            } else {
                preference.color.clear();
            }
        }
        true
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
        &["top-left", "top-right", "bottom-left", "bottom-right"],
        "bottom-right",
        &mut migrated,
    );
    sanitize_bool(table, "show_overlay", false, &mut migrated);
    if !has_autostart || !table["start_with_windows"].is_bool() {
        table.insert(
            "start_with_windows".into(),
            toml::Value::Boolean(autostart_default),
        );
        migrated = true;
    }
    sanitize_desktops(table, &mut migrated);
    sanitize_legacy_colors(table, &mut migrated);

    let mut settings: Settings = document.try_into().map_err(io::Error::other)?;
    migrated |= settings.migrate_legacy_colors();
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
        true
    });
}

fn sanitize_legacy_colors(table: &mut toml::map::Map<String, toml::Value>, migrated: &mut bool) {
    let Some(value) = table.get_mut("desktop_colors") else {
        return;
    };
    let Some(colors) = value.as_table_mut() else {
        table.remove("desktop_colors");
        *migrated = true;
        return;
    };
    colors.retain(|_, color| {
        if !color.is_str() {
            *migrated = true;
            false
        } else {
            true
        }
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

fn stable_hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

#[cfg(test)]
mod tests {
    use super::{decode_settings, normalize_color, BadgeMode, DesktopPreference, Settings};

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
    fn configured_name_wins_over_registry_name() {
        let mut settings = Settings::default();
        settings.desktops.insert(
            "{ID}".into(),
            DesktopPreference {
                name: "From config".into(),
                color: "#123456".into(),
            },
        );
        assert_eq!(
            settings.ensure_desktop("{ID}", "From registry").name,
            "From config"
        );
    }

    #[test]
    fn migrates_legacy_colors_into_desktop_preferences() {
        let (settings, migrated) =
            decode_settings(r##"desktop_colors = { "{ID}" = "#1a2b3c" }"##, false).unwrap();
        assert!(migrated);
        assert_eq!(settings.desktops["{ID}"].color, "#1A2B3C");
        assert!(settings.desktop_colors.is_empty());
    }

    #[test]
    fn invalid_current_color_falls_back_to_valid_legacy_color() {
        let (settings, migrated) = decode_settings(
            r##"[desktops."{ID}"]
color = "not-a-color"
[desktop_colors]
"{ID}" = "#1a2b3c""##,
            false,
        )
        .unwrap();
        assert!(migrated);
        assert_eq!(settings.desktops["{ID}"].color, "#1A2B3C");
    }

    #[test]
    fn valid_current_color_wins_over_legacy_color() {
        let (settings, _) = decode_settings(
            r##"[desktops."{ID}"]
color = "#abcdef"
[desktop_colors]
"{ID}" = "#123456""##,
            false,
        )
        .unwrap();
        assert_eq!(settings.desktops["{ID}"].color, "#ABCDEF");
    }

    #[test]
    fn invalid_enum_does_not_discard_other_preferences() {
        let (settings, migrated) = decode_settings(
            r##"badge_mode = "not-a-mode"
show_overlay = true
overlay_position = "top-left"
start_with_windows = true"##,
            false,
        )
        .unwrap();
        assert!(migrated);
        assert_eq!(settings.badge_mode, BadgeMode::Index);
        assert!(settings.show_overlay);
        assert_eq!(settings.overlay_position, super::OverlayPosition::TopLeft);
        assert!(settings.start_with_windows);
    }

    #[test]
    fn malformed_fields_are_replaced_without_losing_valid_values() {
        let (settings, migrated) = decode_settings(
            r##"badge_mode = "initial"
show_overlay = "invalid"
start_with_windows = false"##,
            true,
        )
        .unwrap();
        assert!(migrated);
        assert_eq!(settings.badge_mode, BadgeMode::Initial);
        assert!(!settings.show_overlay);
        assert!(!settings.start_with_windows);
    }

    #[test]
    fn batch_updates_are_atomic_when_a_later_color_is_invalid() {
        let mut settings = Settings::default();
        settings.desktops.insert(
            "{A}".into(),
            DesktopPreference {
                name: "Before A".into(),
                color: "#010203".into(),
            },
        );
        settings.desktops.insert(
            "{B}".into(),
            DesktopPreference {
                name: "Before B".into(),
                color: "#040506".into(),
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

        let (legacy, migrated) = decode_settings("show_overlay = true", true).unwrap();
        assert!(migrated);
        assert!(legacy.start_with_windows);
    }

    #[test]
    fn settings_selections_serialize_and_round_trip() {
        let (mut settings, _) = decode_settings("", false).unwrap();
        settings.badge_mode = BadgeMode::Initial;
        settings.overlay_position = super::OverlayPosition::TopLeft;
        let text = toml::to_string_pretty(&settings).unwrap();
        let (round_trip, _) = decode_settings(&text, false).unwrap();
        assert_eq!(round_trip.badge_mode, BadgeMode::Initial);
        assert_eq!(round_trip.overlay_position, super::OverlayPosition::TopLeft);
    }
}
