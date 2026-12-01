use std::{io, sync::mpsc};

use crate::{
    config::{BadgeMode, OverlayPosition, Settings, SettingsStore},
    desktop::{
        model::DesktopState,
        registry,
        watcher::{AppEvent, WatchMessage, Watcher},
    },
    ui::{
        overlay::OverlayState,
        tray::{Tray, TraySettings, UiAction},
    },
    win32::{
        autostart, hotkey,
        overlay::OverlayWindow,
        window::{HiddenWindow, PumpEvent},
    },
};

pub fn run(_wake_tx: mpsc::Sender<()>, _wake_rx: mpsc::Receiver<()>) -> io::Result<()> {
    let store = SettingsStore::new()?;
    let mut settings = store.load_with_autostart_default(autostart::enabled()?)?;
    let saved_settings = settings.clone();
    let mut state = registry::read_state(&mut settings)?;
    sync_desktop_names(&state)?;
    autostart::set_enabled(settings.start_with_windows)?;
    if settings != saved_settings {
        store.save(&settings)?;
    }
    crate::ui::icon_render::prepare_font().map_err(io::Error::other)?;

    let window = HiddenWindow::create()?;
    let (events_tx, events_rx) = mpsc::channel::<AppEvent>();
    let _watcher = Watcher::start(window.wake_handle(), events_tx.clone())?;
    let actions_tx = events_tx.clone();

    let mut overlay_state = OverlayState::default();
    let mut overlay_window = OverlayWindow::create()?;
    if let Some(active) = state.active() {
        overlay_state.update(active.clone(), settings.show_overlay);
    }
    update_overlay(&mut overlay_window, &overlay_state, &settings, false)?;
    let label = badge_label(&settings, &state);
    let tray = Tray::create(
        &state,
        &label,
        TraySettings {
            overlay: settings.show_overlay,
            autostart: settings.start_with_windows,
            badge_mode: settings.badge_mode,
            overlay_position: settings.overlay_position,
        },
        actions_tx,
        window.wake_handle(),
    )
    .map_err(io::Error::other)?;

    let mut pending_registry = false;
    let mut should_exit = false;
    loop {
        match window.pump(u32::MAX)? {
            PumpEvent::Quit => break,
            PumpEvent::TaskbarCreated => {
                // The tray window handles TaskbarCreated directly.
            }
            PumpEvent::Messages
            | PumpEvent::RegistryChanged
            | PumpEvent::AppEvent
            | PumpEvent::Timeout => {}
        }

        let mut should_refresh = false;
        let mut desktop_switched = false;
        let mut switch_guid = None;
        loop {
            match events_rx.try_recv() {
                Ok(AppEvent::Watch(WatchMessage::Changed)) => pending_registry = true,
                Ok(AppEvent::Watch(WatchMessage::Error(message))) => {
                    eprintln!("Registry watcher: {message}")
                }
                Ok(AppEvent::Action(UiAction::Exit)) => should_exit = true,
                Ok(AppEvent::Action(UiAction::Switch(guid))) => switch_guid = Some(guid),
                Ok(AppEvent::Action(action)) => {
                    match apply_action(action, &mut settings, &mut state, &store)? {
                        ActionOutcome::NoChange => {}
                        ActionOutcome::Refresh => should_refresh = true,
                        ActionOutcome::Persist => {
                            store.save(&settings)?;
                            autostart::set_enabled(settings.start_with_windows)?;
                            sync_desktop_names(&state)?;
                            should_refresh = true;
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
            }
        }

        if should_exit {
            break;
        }

        if pending_registry || switch_guid.is_some() {
            pending_registry = false;
            let old_active = state.active_index;
            let next = registry::read_state(&mut settings)?;
            sync_desktop_names(&next)?;
            if next != state {
                desktop_switched = next.active_index != old_active;
                state = next;
                store.save(&settings)?;
                should_refresh = true;
            }
            if let Some(guid) = switch_guid {
                if let Some(delta) = switch_delta_for_guid(&state, &guid) {
                    hotkey::switch_by_delta(delta)?;
                }
            }
        }

        if pending_registry {
            pending_registry = false;
            let next = registry::read_state(&mut settings)?;
            sync_desktop_names(&next)?;
            if next != state {
                desktop_switched = next.active_index != state.active_index;
                state = next;
                store.save(&settings)?;
                should_refresh = true;
            }
        }

        if should_refresh {
            if let Some(active) = state.active() {
                overlay_state.update(active.clone(), settings.show_overlay);
            } else {
                overlay_state.visible = false;
            }
            update_overlay(
                &mut overlay_window,
                &overlay_state,
                &settings,
                desktop_switched,
            )?;
            let label = badge_label(&settings, &state);
            tray.refresh(
                &state,
                &label,
                settings.show_overlay,
                settings.start_with_windows,
                settings.badge_mode,
                settings.overlay_position,
            )
            .map_err(io::Error::other)?;
        }
    }
    Ok(())
}

fn update_overlay(
    window: &mut OverlayWindow,
    overlay: &OverlayState,
    settings: &Settings,
    desktop_switched: bool,
) -> io::Result<()> {
    let desktop = overlay.desktop.as_ref();
    let position = match settings.overlay_position {
        OverlayPosition::TopLeft => "top-left",
        OverlayPosition::TopRight => "top-right",
        OverlayPosition::BottomLeft => "bottom-left",
        OverlayPosition::BottomRight => "bottom-right",
    };
    window.update(
        desktop.map(|desktop| desktop.name.as_str()),
        desktop.map(|desktop| desktop.index),
        desktop.map(|desktop| desktop.color.as_str()),
        overlay.visible || desktop_switched,
        settings.show_overlay,
        position,
    )
}

fn sync_desktop_names(state: &DesktopState) -> io::Result<()> {
    registry::sync_desktop_names(state)
}

fn switch_delta_for_guid(state: &DesktopState, guid: &str) -> Option<isize> {
    let target_index = state
        .desktops
        .iter()
        .find(|desktop| desktop.guid == guid)?
        .index;
    let active_index = state.active_index?;
    Some(target_index as isize - active_index as isize)
}

fn badge_label(settings: &Settings, state: &DesktopState) -> String {
    let Some(active) = state.active() else {
        return "?".into();
    };
    match &settings.badge_mode {
        BadgeMode::Index => (active.index + 1).to_string(),
        BadgeMode::Initial => active
            .name
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .collect(),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ActionOutcome {
    NoChange,
    Refresh,
    Persist,
}

fn apply_action(
    action: UiAction,
    settings: &mut Settings,
    state: &mut DesktopState,
    store: &SettingsStore,
) -> io::Result<ActionOutcome> {
    let mut changed = false;
    match action {
        UiAction::Rename => {
            let snapshot = topology_snapshot(state);
            if let Some(edits) = crate::win32::dialog::edit_all_desktops(&state.desktops)? {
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
                        *settings = refreshed_settings;
                        *state = current;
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
            settings.show_overlay = !settings.show_overlay;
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
        UiAction::OpenConfig => {
            let _ = std::process::Command::new("notepad.exe")
                .arg(store.path())
                .spawn();
        }
        UiAction::Reload => {
            *settings = store.load_with_autostart_default(autostart::enabled()?)?;
            *state = registry::read_state(settings)?;
            sync_desktop_names(state)?;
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

fn topology_snapshot(state: &DesktopState) -> Vec<(String, usize)> {
    state
        .desktops
        .iter()
        .map(|desktop| (desktop.guid.clone(), desktop.index))
        .collect()
}

fn edits_match_topology(
    edits: &[crate::win32::dialog::DesktopEdit],
    topology: &[(String, usize)],
) -> bool {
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
    edits: Option<&[crate::win32::dialog::DesktopEdit]>,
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
        apply_editor_edits, badge_label, edits_match_topology, switch_delta_for_guid,
        topology_snapshot, EditorApply,
    };
    use crate::{
        config::{BadgeMode, Settings},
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

    #[test]
    fn badge_label_respects_configured_mode() {
        let state = DesktopState {
            desktops: vec![DesktopInfo {
                guid: "{ID}".into(),
                index: 1,
                name: "work".into(),
                color: "#2563EB".into(),
            }],
            active_index: Some(0),
        };
        let mut settings = Settings::default();
        assert_eq!(badge_label(&settings, &state), "2");
        settings.badge_mode = BadgeMode::Initial;
        assert_eq!(badge_label(&settings, &state), "W");
    }
}
