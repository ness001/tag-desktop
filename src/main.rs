#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg(windows)]

mod app;
mod config;
mod desktop;
mod ui;
mod win32;

use std::sync::mpsc;

fn main() {
    std::panic::set_hook(Box::new(|info| eprintln!("tag-desktop: {info}")));
    if !win32::initialize_common_controls() {
        eprintln!("Could not initialize standard Windows controls");
        return;
    }
    let _instance = match win32::single_instance() {
        Ok(Some(instance)) => instance,
        Ok(None) => return,
        Err(error) => {
            eprintln!("Could not create instance mutex: {error}");
            return;
        }
    };
    let (wake_tx, wake_rx) = mpsc::channel();
    if let Err(error) = app::run(wake_tx, wake_rx) {
        eprintln!("Tag Desktop exited: {error}");
    }
}
