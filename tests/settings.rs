use katran::{Command, Request, Service, interaction::View, settings::Settings};
fn call(s: &mut Service, c: Command) -> serde_json::Value {
    s.execute(Request {
        api_version: 1,
        request_id: "settings-test".into(),
        command: c,
    })
}
#[test]
fn settings_persist_validate_and_do_not_delete_cache() {
    let old: Settings = serde_json::from_str("{}").unwrap();
    assert!(old.capture_on_start);
    assert!(!old.search_keyboard_only);
    assert!(!old.link_favicons_online);
    assert!(!old.video_gpu_acceleration);
    assert!(
        serde_json::to_value(&old)
            .unwrap()
            .get("video_gpu_acceleration")
            .is_none()
    );
    let root = tempfile::tempdir().unwrap();
    let mut api = Service::open(root.path(), 100).unwrap();
    let defaults: Settings =
        serde_json::from_value(call(&mut api, Command::GetSettings)["result"].clone()).unwrap();
    assert!(defaults.capture_on_start);
    assert!(!defaults.video_gpu_acceleration);
    let settings = Settings {
        language: katran::settings::Language::English,
        translation_target: Default::default(),
        translation_numbered_only: false,
        theme: Default::default(),
        window_resizable: false,
        desktop_wallpaper_id: None,
        sort_notifications: true,
        pods_enabled: false,
        pods_tile_size: 96,
        pods_columns: 9,
        links_columns: 8,
        overlay_hotkey: String::new(),
        tab_hotkeys: Default::default(),
        emoji_font: "apple".into(),
        sort: Default::default(),
        tab_preferences: Default::default(),
        quota_bytes: 200,
        gallery_columns: 4,
        stream_rows: 3,
        tab_order: katran::tab_layout::default_order(),
        hidden_tabs: Vec::new(),
        text_enabled: false,
        links_enabled: false,
        tables_enabled: false,
        card_width: 280.0,
        default_view: View::List,
        capture_on_start: false,
        search_keyboard_only: true,
        link_favicons_online: true,
        folder_ai_gpu: false,
        video_gpu_acceleration: true,
        sharex_folder: None,
        downloads_folder: None,
        downloads_enabled: true,
        ..Settings::default()
    };
    assert_eq!(
        call(&mut api, Command::SetSettings { settings })["ok"],
        true
    );
    assert_eq!(
        call(&mut api, Command::ShowSettings)["result"]["settings_open"],
        true
    );
    drop(api);
    let mut api = Service::open(root.path(), 100).unwrap();
    let saved = call(&mut api, Command::GetSettings);
    assert_eq!(saved["result"]["card_width"], 280.0);
    assert_eq!(
        call(&mut api, Command::Interaction)["result"]["view"],
        "list"
    );
    assert_eq!(saved["result"]["search_keyboard_only"], true);
    assert_eq!(saved["result"]["link_favicons_online"], true);
    assert_eq!(saved["result"]["capture_on_start"], false);
    assert_eq!(saved["result"]["video_gpu_acceleration"], true);
    call(
        &mut api,
        Command::IngestBytes {
            name: "test.bin".into(),
            bytes: vec![1, 2],
            source: "test".into(),
        },
    );
    let mut settings = Settings::defaults(1);
    settings.card_width = 280.0;
    assert_eq!(
        call(&mut api, Command::SetSettings { settings })["error"]["code"],
        "invalid_settings"
    );
    assert_eq!(call(&mut api, Command::Status)["result"]["cached_bytes"], 2);
}
