use std::io;

use crate::{
    config::{Settings, SettingsStore},
    desktop::{model::DesktopState, registry},
    i18n,
    ui::tray::UiAction,
    win32::{autostart, dialog::DesktopEdit, hotkey},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ActionOutcome {
    NoChange,
    Refresh,
    Persist,
}

pub(super) fn apply_action(
    action: UiAction,
    settings: &mut Settings,
    state: &mut DesktopState,
    store: &SettingsStore,
) -> io::Result<ActionOutcome> {
    let mut changed = false;
    match action {
        UiAction::Rename => {
            let snapshot = topology_snapshot(state);
            let strings = i18n::strings(i18n::resolve_language(settings.language));
            if let Some(edits) = crate::win32::dialog::edit_all_desktops(&state.desktops, strings)?
            {
                let mut refreshed_settings = settings.clone();
                let mut current = registry::read_state(&mut refreshed_settings)?;
                match apply_editor_edits(
                    &mut refreshed_settings,
                    Some(&edits),
                    &snapshot,
                    &topology_snapshot(&current),
                )? {
                    EditorApply::Canceled => {}
                    EditorApply::StaleTopology => {
                        let settings_changed = *settings != refreshed_settings;
                        *settings = refreshed_settings;
                        *state = current;
                        if settings_changed {
                            store.save(settings)?;
                        }
                        return Ok(ActionOutcome::Refresh);
                    }
                    EditorApply::Applied => {
                        for desktop in &mut current.desktops {
                            let preference = refreshed_settings
                                .desktops
                                .get(&desktop.guid)
                                .expect("validated edits cover every desktop");
                            desktop.name = preference.name.clone();
                            desktop.color = preference.color.clone();
                        }
                        *settings = refreshed_settings;
                        *state = current;
                        changed = true;
                    }
                }
            }
        }
        UiAction::Switch(guid) => {
            if let Some(delta) = switch_delta_for_guid(state, &guid) {
                hotkey::switch_by_delta(delta)?;
            }
        }
        UiAction::ToggleOverlay => {
            settings.keep_overlay = !settings.keep_overlay;
            changed = true;
        }
        UiAction::ToggleAutostart => {
            settings.start_with_windows = !settings.start_with_windows;
            changed = true;
        }
        UiAction::SetBadgeMode(mode) if settings.badge_mode != mode => {
            settings.badge_mode = mode;
            changed = true;
        }
        UiAction::SetBadgeMode(_) => {}
        UiAction::SetOverlayPosition(position) if settings.overlay_position != position => {
            settings.overlay_position = position;
            changed = true;
        }
        UiAction::SetOverlayPosition(_) => {}
        UiAction::SetLanguage(language) if settings.language != language => {
            settings.language = language;
            changed = true;
        }
        UiAction::SetLanguage(_) => {}
        UiAction::CheckUpdates => unreachable!("update check is handled by the app loop"),
        UiAction::OpenConfig => {
            let _ = std::process::Command::new("notepad.exe")
                .arg(store.path())
                .spawn();
        }
        UiAction::Reload => {
            *settings = store.load_with_autostart_default(autostart::enabled()?)?;
            *state = registry::read_state(settings)?;
            registry::sync_desktop_names(state)?;
            changed = true;
        }
        UiAction::Exit => unreachable!("exit action is handled by the app loop"),
    }
    Ok(if changed {
        ActionOutcome::Persist
    } else {
        ActionOutcome::NoChange
    })
}

pub(super) fn switch_delta_for_guid(state: &DesktopState, guid: &str) -> Option<isize> {
    let target_index = state
        .desktops
        .iter()
        .find(|desktop| desktop.guid == guid)?
        .index;
    let active_index = state.active_index?;
    Some(target_index as isize - active_index as isize)
}

fn topology_snapshot(state: &DesktopState) -> Vec<(String, usize)> {
    state
        .desktops
        .iter()
        .map(|desktop| (desktop.guid.clone(), desktop.index))
        .collect()
}

fn edits_match_topology(edits: &[DesktopEdit], topology: &[(String, usize)]) -> bool {
    edits.len() == topology.len()
        && edits
            .iter()
            .zip(topology)
            .all(|(edit, (guid, _))| &edit.guid == guid)
}

enum EditorApply {
    Canceled,
    StaleTopology,
    Applied,
}

fn apply_editor_edits(
    settings: &mut Settings,
    edits: Option<&[DesktopEdit]>,
    opened_topology: &[(String, usize)],
    current_topology: &[(String, usize)],
) -> io::Result<EditorApply> {
    let Some(edits) = edits else {
        return Ok(EditorApply::Canceled);
    };
    if opened_topology != current_topology {
        return Ok(EditorApply::StaleTopology);
    }
    if !edits_match_topology(edits, opened_topology) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "desktop editor returned edits that do not match the current desktop list",
        ));
    }
    let preferences: Vec<_> = edits
        .iter()
        .map(|edit| (edit.guid.clone(), edit.name.clone(), edit.color.clone()))
        .collect();
    settings.set_desktops(&preferences)?;
    Ok(EditorApply::Applied)
}

#[cfg(test)]
mod tests {
    use super::{
        apply_editor_edits, edits_match_topology, switch_delta_for_guid, topology_snapshot,
        EditorApply,
    };
    use crate::{
        config::Settings,
        desktop::model::{DesktopInfo, DesktopState},
        win32::dialog::DesktopEdit,
    };

    #[test]
    fn switch_delta_resolves_guid_against_current_desktop_order() {
        let state = DesktopState {
            desktops: vec![
                DesktopInfo {
                    guid: "{A}".into(),
                    index: 0,
                    name: "A".into(),
                    color: "#2563EB".into(),
                },
                DesktopInfo {
                    guid: "{C}".into(),
                    index: 1,
                    name: "C".into(),
                    color: "#059669".into(),
                },
                DesktopInfo {
                    guid: "{B}".into(),
                    index: 2,
                    name: "B".into(),
                    color: "#D97706".into(),
                },
            ],
            active_index: Some(0),
        };
        assert_eq!(switch_delta_for_guid(&state, "{B}"), Some(2));
        assert_eq!(switch_delta_for_guid(&state, "{STALE}"), None);
    }

    #[test]
    fn topology_snapshot_tracks_guid_order_and_index() {
        let state = DesktopState {
            desktops: vec![
                DesktopInfo {
                    guid: "{A}".into(),
                    index: 0,
                    name: "A".into(),
                    color: "#010203".into(),
                },
                DesktopInfo {
                    guid: "{B}".into(),
                    index: 1,
                    name: "B".into(),
                    color: "#040506".into(),
                },
            ],
            active_index: Some(0),
        };
        let snapshot = topology_snapshot(&state);
        assert_eq!(snapshot, vec![("{A}".into(), 0), ("{B}".into(), 1)]);
        assert!(edits_match_topology(
            &[
                DesktopEdit {
                    guid: "{A}".into(),
                    name: "A1".into(),
                    color: "#010203".into()
                },
                DesktopEdit {
                    guid: "{B}".into(),
                    name: "B1".into(),
                    color: "#040506".into()
                },
            ],
            &snapshot,
        ));
        assert!(!edits_match_topology(
            &[
                DesktopEdit {
                    guid: "{B}".into(),
                    name: "B1".into(),
                    color: "#040506".into()
                },
                DesktopEdit {
                    guid: "{A}".into(),
                    name: "A1".into(),
                    color: "#010203".into()
                },
            ],
            &snapshot,
        ));
        assert!(!edits_match_topology(
            &[DesktopEdit {
                guid: "{A}".into(),
                name: "A1".into(),
                color: "#010203".into()
            }],
            &snapshot,
        ));
    }

    #[test]
    fn cancel_does_not_change_settings() {
        let mut settings = Settings::default();
        settings
            .set_desktops(&[("{A}".into(), "Before".into(), "#010203".into())])
            .unwrap();
        let before = settings.clone();
        assert!(matches!(
            apply_editor_edits(
                &mut settings,
                None,
                &[("{A}".into(), 0)],
                &[("{A}".into(), 0)]
            )
            .unwrap(),
            EditorApply::Canceled
        ));
        assert_eq!(settings, before);
    }

    #[test]
    fn changed_desktop_order_rejects_all_edits_without_mutation() {
        let mut settings = Settings::default();
        settings
            .set_desktops(&[("{A}".into(), "Before".into(), "#010203".into())])
            .unwrap();
        let before = settings.clone();
        let edits = [
            DesktopEdit {
                guid: "{A}".into(),
                name: "After A".into(),
                color: "#AABBCC".into(),
            },
            DesktopEdit {
                guid: "{B}".into(),
                name: "After B".into(),
                color: "#DDEEFF".into(),
            },
        ];
        let result = apply_editor_edits(
            &mut settings,
            Some(&edits),
            &[("{A}".into(), 0), ("{B}".into(), 1)],
            &[("{B}".into(), 0), ("{A}".into(), 1)],
        )
        .unwrap();
        assert!(matches!(result, EditorApply::StaleTopology));
        assert_eq!(settings, before);
    }

    #[test]
    fn batch_apply_maps_edits_by_guid_after_full_topology_match() {
        let topology = vec![("{A}".into(), 0), ("{B}".into(), 1)];
        let edits = [
            DesktopEdit {
                guid: "{A}".into(),
                name: "Work".into(),
                color: "#112233".into(),
            },
            DesktopEdit {
                guid: "{B}".into(),
                name: "Play".into(),
                color: "#445566".into(),
            },
        ];
        let mut settings = Settings::default();
        assert!(matches!(
            apply_editor_edits(&mut settings, Some(&edits), &topology, &topology).unwrap(),
            EditorApply::Applied
        ));
        assert_eq!(settings.desktops["{A}"].name, "Work");
        assert_eq!(settings.desktops["{B}"].name, "Play");
    }
}
