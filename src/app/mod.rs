mod actions;
mod updater;

use std::{io, sync::mpsc};

use crate::{
    config::{BadgeMode, OverlayPosition, Settings, SettingsStore},
    desktop::{
        model::DesktopState,
        registry,
        watcher::{AppEvent, WatchMessage, Watcher},
    },
    i18n,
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

use actions::{apply_action, switch_delta_for_guid, ActionOutcome};
use updater::{handle_update_event, spawn_update_check};

pub fn run(_wake_tx: mpsc::Sender<()>, _wake_rx: mpsc::Receiver<()>) -> io::Result<()> {
    let store = SettingsStore::new()?;
    let mut settings = store.load_with_autostart_default(autostart::enabled()?)?;
    let saved_settings = settings.clone();
    let mut state = registry::read_state(&mut settings)?;
    registry::sync_desktop_names(&state)?;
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
        overlay_state.update(active.clone(), settings.keep_overlay);
    }
    update_overlay(&mut overlay_window, &overlay_state, &settings, false)?;
    let label = badge_label(&settings, &state);
    let tray = Tray::create(
        &state,
        &label,
        tray_settings(&settings),
        actions_tx,
        window.wake_handle(),
    )
    .map_err(io::Error::other)?;

    spawn_update_check(events_tx.clone(), window.wake_handle(), false);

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
                Ok(AppEvent::Action(UiAction::CheckUpdates)) => {
                    spawn_update_check(events_tx.clone(), window.wake_handle(), true);
                }
                Ok(AppEvent::Update(event)) => {
                    if handle_update_event(event, &settings, &events_tx, window.wake_handle()) {
                        should_exit = true;
                    }
                }
                Ok(AppEvent::Action(action)) => {
                    match apply_action(action, &mut settings, &mut state, &store)? {
                        ActionOutcome::NoChange => {}
                        ActionOutcome::Refresh => should_refresh = true,
                        ActionOutcome::Persist => {
                            store.save(&settings)?;
                            autostart::set_enabled(settings.start_with_windows)?;
                            registry::sync_desktop_names(&state)?;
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
            let saved_settings = settings.clone();
            let next = registry::read_state(&mut settings)?;
            registry::sync_desktop_names(&next)?;
            let settings_changed = settings != saved_settings;
            if next != state {
                desktop_switched = next.active_index != old_active;
                state = next;
                should_refresh = true;
            }
            if settings_changed || should_refresh {
                store.save(&settings)?;
            }
            if let Some(guid) = switch_guid {
                if let Some(delta) = switch_delta_for_guid(&state, &guid) {
                    hotkey::switch_by_delta(delta)?;
                }
            }
        }

        if pending_registry {
            pending_registry = false;
            let saved_settings = settings.clone();
            let next = registry::read_state(&mut settings)?;
            registry::sync_desktop_names(&next)?;
            let settings_changed = settings != saved_settings;
            if next != state {
                desktop_switched = next.active_index != state.active_index;
                state = next;
                should_refresh = true;
            }
            if settings_changed || should_refresh {
                store.save(&settings)?;
            }
        }

        if should_refresh {
            if let Some(active) = state.active() {
                overlay_state.update(active.clone(), settings.keep_overlay);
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
            tray.refresh(&state, &label, tray_settings(&settings))
                .map_err(io::Error::other)?;
        }
    }
    Ok(())
}

fn tray_settings(settings: &Settings) -> TraySettings {
    TraySettings {
        overlay: settings.keep_overlay,
        autostart: settings.start_with_windows,
        badge_mode: settings.badge_mode,
        overlay_position: settings.overlay_position,
        language: settings.language,
        resolved_lang: i18n::resolve_language(settings.language),
    }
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
        settings.keep_overlay,
        position,
    )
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

#[cfg(test)]
mod tests {
    use super::badge_label;
    use crate::{
        config::{BadgeMode, Settings},
        desktop::model::{DesktopInfo, DesktopState},
    };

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
