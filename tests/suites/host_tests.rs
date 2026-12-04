//! Dispatcher, Windows host, command-line protocol and updater.

#[path = "../diagnostics.rs"]
mod diagnostics;
#[path = "../domain_jobs.rs"]
mod domain_jobs;
#[path = "../folder_launch.rs"]
mod folder_launch;
#[path = "../global_hotkey_keyboard.rs"]
mod global_hotkey_keyboard;
#[path = "../known_folders_api.rs"]
mod known_folders_api;
#[path = "../open_apps_api.rs"]
mod open_apps_api;
#[path = "../open_file_api.rs"]
mod open_file_api;
#[path = "../overlay.rs"]
mod overlay;
#[path = "../overlay_api.rs"]
mod overlay_api;
#[path = "../paste_intent_api.rs"]
mod paste_intent_api;
#[path = "../stdio.rs"]
mod stdio;
#[path = "../tab_global_hotkeys_api.rs"]
mod tab_global_hotkeys_api;
#[path = "../tab_hotkey_windows.rs"]
mod tab_hotkey_windows;
#[path = "../tray.rs"]
mod tray;
#[path = "../updater.rs"]
mod updater;
#[path = "../window_activation.rs"]
mod window_activation;
#[path = "../wire_v2_api.rs"]
mod wire_v2_api;
