use std::sync::mpsc;

use crate::{
    config::Settings,
    desktop::watcher::{AppEvent, UpdateEvent},
    i18n,
    win32::window::{WakeHandle, WM_APP_EVENT},
};

pub(super) fn spawn_update_check(tx: mpsc::Sender<AppEvent>, wake: WakeHandle, manual: bool) {
    let _ = std::thread::Builder::new()
        .name("tag-desktop-update-check".into())
        .spawn(move || {
            let event = match crate::update::check_latest_release() {
                Ok(Some(release)) => UpdateEvent::Available(release, manual),
                Ok(None) => UpdateEvent::UpToDate(manual),
                Err(error) => UpdateEvent::Error(error.to_string(), manual),
            };
            if tx.send(AppEvent::Update(event)).is_ok() {
                wake.post(WM_APP_EVENT);
            }
        });
}

pub(super) fn handle_update_event(
    event: UpdateEvent,
    settings: &Settings,
    tx: &mpsc::Sender<AppEvent>,
    wake: WakeHandle,
) -> bool {
    let s = i18n::strings(i18n::resolve_language(settings.language));
    match event {
        UpdateEvent::Available(release, _manual) => {
            let prompt = format!(
                "{}\n\nv{} -> v{}",
                s.update_available_prompt,
                crate::update::current_version(),
                release.version
            );
            if crate::win32::message_confirm(s.update_title, &prompt) {
                let tx = tx.clone();
                let _ = std::thread::Builder::new()
                    .name("tag-desktop-update-download".into())
                    .spawn(move || {
                        let next = match crate::update::download_and_prepare_update(&release) {
                            Ok(path) => UpdateEvent::Ready(path),
                            Err(error) => UpdateEvent::Error(error.to_string(), true),
                        };
                        if tx.send(AppEvent::Update(next)).is_ok() {
                            wake.post(WM_APP_EVENT);
                        }
                    });
            }
            false
        }
        UpdateEvent::UpToDate(manual) => {
            if manual {
                let text = format!(
                    "{} (v{}).",
                    s.update_up_to_date,
                    crate::update::current_version()
                );
                crate::win32::message_info(s.update_title, &text);
            }
            false
        }
        UpdateEvent::Error(message, manual) => {
            if manual {
                let text = format!("{} {message}", s.update_failed_prefix);
                crate::win32::message_error(s.update_title, &text);
            } else {
                eprintln!("Update check failed: {message}");
            }
            false
        }
        UpdateEvent::Ready(staged_exe) => match crate::update::launch_updater(&staged_exe) {
            Ok(()) => true,
            Err(error) => {
                let text = format!("{} {error}", s.update_failed_prefix);
                crate::win32::message_error(s.update_title, &text);
                false
            }
        },
    }
}
