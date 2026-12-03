#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod action_icons;
mod action_menu_ui;
mod action_row;
mod api_client;
mod app_identity;
mod audio_extract_ui;
mod category_divider;
#[cfg(feature = "clipboard-events")]
mod clipboard_events_ui;
mod details_metadata_ui;
mod details_view_ui;
mod emoji_ai_ui;
mod emoji_categories_ui;
mod files_file_picker;
mod gallery_card;
mod glass_lab;
mod i18n;
mod images;
mod info_bar;
mod input_log;
mod launch_args;
mod link_card_ui;
mod markdown_ui;
mod media_preview_ui;
mod native_drag_ui;
mod navigation_input;
mod open_apps_ui;
mod optical_gpu;
mod overlay_ui;
mod palette;
mod pinned_ui;
mod shelf_search_input;

#[cfg(test)]
mod tag_lifecycle_tests {
    use super::*;
    #[test]
    fn losing_focus_or_hiding_releases_tag_modal_input() {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::tests::test_shelf(root.path());
        let ctx = egui::Context::default();
        app.tag_menu.open = true;
        assert!(app.modal_owns_input());
        let mut output = ctx.run_ui(
            egui::RawInput {
                focused: false,
                events: vec![egui::Event::WindowFocused(false)],
                ..Default::default()
            },
            |ui| app.tag_menu_lifecycle(ui.ctx()),
        );
        output.textures_delta.clear();
        assert!(!app.tag_menu.open && !app.modal_owns_input());
        let mut output = ctx.run_ui(
            egui::RawInput {
                focused: true,
                events: vec![egui::Event::WindowFocused(true)],
                ..Default::default()
            },
            |ui| {
                app.tag_menu.open = true;
                app.apply_window_visibility(ui.ctx(), false);
                assert!(!app.tag_menu.open && !app.modal_owns_input());
            },
        );
        output.textures_delta.clear();
    }
}
mod pods_ui;
mod preview_hints;
mod restart_ui;
mod scroll_inertia_ui;
mod settings_ui;
mod shelf_view;
mod shortcuts_ui;
mod single_instance;
mod sorting_input;
mod sorting_ui;
mod source_jobs;
mod special_mode_bar;
mod summon_animation;
mod tab_bar;
mod tab_hotkey_ui;
mod tab_preload_ui;
mod table_preview_ui;
mod tag_material_ui;
mod tag_menu_ui;
mod tag_settings_ui;
mod text_preview_ui;
mod theme_file_picker;
mod theme_ui;
mod ui_fonts;
mod ui_foundation;
mod ui_style;
mod updates_ui;
mod upscale_ui;
mod video_background_ui;
mod window_material;
mod workspace_ui;
use base64::Engine;
use eframe::egui::{self, Color32, RichText, Vec2};
use katran::{Command, DEFAULT_QUOTA, Request, Service, interaction::SelectionMode};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};
#[cfg(any(not(feature = "clipboard-events"), test))]
const CLIPBOARD_POLL_INTERVAL: Duration = Duration::from_millis(250);
#[cfg(any(not(feature = "clipboard-events"), test))]
fn poll_delay(elapsed: Duration) -> Duration {
    CLIPBOARD_POLL_INTERVAL.saturating_sub(elapsed)
}
const BUILD_LABEL: &str = if cfg!(feature = "clipboard-events-test") {
    concat!("Katran · EVENTS TEST · ", env!("CARGO_PKG_VERSION"))
} else if cfg!(feature = "clipboard-events") {
    concat!("Katran · ", env!("CARGO_PKG_VERSION"))
} else {
    concat!("Katran · ", env!("CARGO_PKG_VERSION"), " · Legacy Polling")
};
fn clipboard_changed(result: &Value) -> bool {
    result["captured"].as_u64().is_some_and(|count| count > 0)
}
fn video_arrow_modifiers(modifiers: egui::Modifiers) -> bool {
    !modifiers.mac_cmd
        && ((modifiers.ctrl && !modifiers.shift && !modifiers.alt)
            || (!modifiers.ctrl && !modifiers.command && (modifiers.shift ^ modifiers.alt)))
}
/// Modified video arrows are consumed before shelf selection/navigation.
fn take_video_seek_keys(ctx: &egui::Context) -> Option<i64> {
    ctx.input_mut(|input| {
        let mut amount = None;
        input.events.retain(|event| {
            let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            if !matches!(key, egui::Key::ArrowLeft | egui::Key::ArrowRight)
                || !video_arrow_modifiers(*modifiers)
            {
                return true;
            }
            if !modifiers.alt {
                let delta = if modifiers.ctrl { 1000 } else { 10000 };
                let delta = if *key == egui::Key::ArrowLeft {
                    -delta
                } else {
                    delta
                };
                amount = Some(amount.unwrap_or(0i64).saturating_add(delta));
            }
            false
        });
        amount
    })
}
fn video_frame_hold_direction(ctx: &egui::Context) -> Option<bool> {
    ctx.input(|input| {
        let m = input.modifiers;
        if !input.focused || !m.alt || m.ctrl || m.shift || m.command || m.mac_cmd {
            return None;
        }
        match (
            input.key_down(egui::Key::ArrowLeft),
            input.key_down(egui::Key::ArrowRight),
        ) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        }
    })
}
fn search_or_text_edit_focused(ctx: &egui::Context) -> bool {
    let focused = ctx.memory(|memory| memory.focused());
    focused.is_some_and(|id| {
        id == egui::Id::new("shelf-search") || egui::TextEdit::load_state(ctx, id).is_some()
    })
}
fn item_failures(items: &Value) -> String {
    items
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["ok"] == false || item.get("ok").is_none())
        .map(|item| {
            let name = item["path"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| item["id"].as_i64().map(|id| format!("#{id}")))
                .unwrap_or_else(|| i18n::tr("Объект", "Item").into());
            let error = item["error"]
                .as_str()
                .or_else(|| item["error"]["message"].as_str())
                .unwrap_or(i18n::tr("Ошибка", "Error"));
            if let Some(path) = item["recovery_path"].as_str() {
                if i18n::is_english() {
                    format!("{name}: {error} · File saved: {path}")
                } else {
                    format!("{name}: {error} · Файл сохранён: {path}")
                }
            } else {
                format!("{name}: {error}")
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}
fn cleanup_message(result: &Value) -> String {
    fn collect(value: &Value, pending: &mut Vec<String>) {
        if pending.len() >= 128 {
            return;
        }
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    if key == "cleanup_pending" {
                        if let Some(paths) = child.as_array() {
                            pending.extend(
                                paths
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .take(128 - pending.len())
                                    .map(str::to_owned),
                            );
                        }
                    } else {
                        collect(child, pending);
                    }
                }
            }
            Value::Array(items) => {
                for child in items {
                    collect(child, pending);
                }
            }
            _ => {}
        }
    }
    let mut pending = Vec::new();
    collect(result, &mut pending);
    if pending.is_empty() {
        String::new()
    } else {
        if i18n::is_english() {
            format!(" · Could not clean temporary data: {}", pending.join("; "))
        } else {
            format!(
                " · Не удалось очистить временные данные: {}",
                pending.join("; ")
            )
        }
    }
}
// Reveal only the part beyond a viewport edge; never recenter a visible row.
fn ensure_visible_offset(offset: f32, viewport: f32, top: f32, height: f32) -> f32 {
    if top < offset {
        top.max(0.0)
    } else if top + height > offset + viewport {
        (top + height - viewport).max(0.0).min(top)
    } else {
        offset
    }
}
use images::Images;
enum UiJob {
    TransferPrepaint {
        command: Box<Command>,
        ctx: egui::Context,
    },
    Domain {
        job_id: katran::domain_jobs::JobId,
        capture: bool,
    },
    // Synthetic transport-loss fixtures only; production never moves a Service.
    #[cfg(test)]
    UnavailableTransport(mpsc::Receiver<(Service, Value, bool)>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TransferKind {
    Copy,
    NotionExport,
    Move,
    Import,
    Paste,
    Delete,
    Recycle,
}
impl TransferKind {
    fn for_command(command: &Command) -> Option<Self> {
        match command {
            Command::CopySelection => Some(Self::Copy),
            Command::TransferSelection => Some(Self::Move),
            Command::AddFolderFiles { .. } => Some(Self::Import),
            Command::RunAction { id } if id == "add_to_katran" => Some(Self::Import),
            Command::PasteToFolder => Some(Self::Paste),
            _ => None,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Copy => i18n::tr("Копирование…", "Copying…"),
            Self::NotionExport => i18n::tr("Загрузка страниц Notion…", "Fetching Notion pages…"),
            Self::Move => i18n::tr("Перемещение…", "Moving…"),
            Self::Import => i18n::tr("Добавление в Катран…", "Adding to Katran…"),
            Self::Paste => i18n::tr("Вставка…", "Pasting…"),
            Self::Delete => i18n::tr("Удаление…", "Deleting…"),
            Self::Recycle => i18n::tr("В корзину…", "Moving to Recycle Bin…"),
        }
    }
}
struct TransferBusy {
    kind: TransferKind,
    visible_since: Option<Instant>,
    painted: bool,
    active: bool,
    prepaint: bool,
}
impl TransferBusy {
    fn show_due(&self) -> bool {
        self.prepaint
    }
}
struct FolderPageJob {
    id: katran::domain_jobs::JobId,
    context: Value,
    append: bool,
    target: usize,
}
struct Shelf {
    #[cfg(feature = "clipboard-events")]
    clipboard_events: clipboard_events_ui::State,
    instance: Option<single_instance::Primary>,
    activation_rx: Option<mpsc::Receiver<()>>,
    activation_pending: bool,
    launch_root: Option<PathBuf>,
    restart_pending: bool,
    native_drag: Option<String>,
    shelf_click: Option<shelf_view::Click>,
    shelf_double_click_delay: f64,
    navigation_input: navigation_input::State,
    shelf_search_input: shelf_search_input::State,
    selection_reset_serial: u64,
    overlay_ui: overlay_ui::State,
    pods_ui: pods_ui::State,
    emoji_ai: emoji_ai_ui::State,
    media_preview: media_preview_ui::State,
    video_background: video_background_ui::State,
    video_background_id: Option<String>,
    video_background_source: Option<video_background_ui::VideoSource>,
    video_visible: bool,
    video_play_hidden: bool,
    native_window: u64,
    logger: Option<katran::diagnostics::Logger>,
    pending_delete: Vec<i64>,
    pending_delete_originals: bool,
    pending_delete_permanent: bool,
    pending_delete_recycle: bool,
    settings_ui: settings_ui::State,
    wallpaper_job: bool,
    wallpaper_notice: Option<(String, Instant)>,
    open_apps: open_apps_ui::State,
    workspace: workspace_ui::State,
    info: info_bar::State,
    pinned_ui: pinned_ui::State,
    tag_menu: tag_menu_ui::State,
    tag_material_cache: tag_material_ui::Cache,
    shortcut_editor: Option<shortcuts_ui::Editor>,
    api: Option<Service>,
    job: Option<UiJob>,
    transfer_busy: Option<TransferBusy>,
    #[cfg(test)]
    transfer_begin_count: usize,
    folder_page_job: Option<FolderPageJob>,
    pending_folder_select_all: bool,
    capture_job: Option<katran::domain_jobs::JobId>,
    link_metadata_jobs: std::collections::VecDeque<katran::domain_jobs::JobId>,
    link_metadata_next_poll: Option<Instant>,
    audio_extract: audio_extract_ui::State,
    upscale: upscale_ui::State,
    preview_warmup: Option<katran::domain_jobs::JobId>,
    pending_preview: Option<(String, Value)>,
    pending_drops: Vec<PathBuf>,
    files_picker: Option<mpsc::Receiver<files_file_picker::PickResult>>,
    pending_file_pick: Option<Vec<PathBuf>>,
    pending_copy: Option<Vec<katran::SelectionRef>>,
    pending_copy_ids: Option<Vec<i64>>,
    pending_transfer_copies: std::collections::VecDeque<(Vec<katran::SelectionRef>, Value, Value)>,
    sources: source_jobs::Sources,
    busy_text_editing: bool,
    pending_tab_action: Option<String>,
    tab_order: Vec<katran::interaction::ShelfTab>,
    shortcuts: Vec<katran::shortcuts::ShortcutInfo>,
    gallery_columns: u8,
    pods_columns: u8,
    links_columns: u8,
    stream_rows: u8,
    pending_density: Vec<String>,
    images: Images,
    gallery_entrance: images::GalleryEntrance,
    text_preview: text_preview_ui::TextPreview,
    text_draft_preview_dirty: bool,
    link_cards: link_card_ui::State,
    link_refresh_last: Option<(usize, usize, usize)>,
    table_preview: table_preview_ui::TablePreview,
    details_metadata: details_metadata_ui::DetailsMetadata,
    events: Vec<Value>,
    next_cursor: Option<String>,
    preloaded_has_more: bool,
    tab_preload: tab_preload_ui::State,
    startup_visuals: tab_preload_ui::StartupVisuals,
    sorting_input: sorting_input::State,
    pending_sort: Option<String>,
    glass_active: bool,
    transparent_viewport: bool,
    sort_notice: Option<(String, Instant)>,
    favorite_notice: Option<(String, Instant)>,
    state: Value,
    query: String,
    loaded_query: String,
    search_keyboard_only: bool,
    experimental_glass_tabs: bool,
    actions: bool,
    action_query: String,
    action_selected: usize,
    focus_actions: bool,
    scroll_actions: bool,
    save: bool,
    destination: String,
    message: String,
    capture: bool,
    #[cfg(any(not(feature = "clipboard-events"), test))]
    last_poll: Instant,
    scroll: bool,
}
// Keep labels and thumbnails usable in narrow windows without changing the preference.
fn effective_gallery_columns(width: f32, desired: u8) -> usize {
    let fit = ((width.max(0.0) + gallery_card::GAP) / (96.0 + gallery_card::GAP))
        .floor()
        .max(1.0) as usize;
    usize::from(desired.clamp(1, 12)).min(fit)
}
fn is_notion_row(event: &Value) -> bool {
    event["id"]
        .as_i64()
        .is_some_and(katran::notion::is_folder_page_id)
}

fn mode(m: egui::Modifiers) -> SelectionMode {
    if m.shift {
        SelectionMode::Range
    } else if m.ctrl {
        SelectionMode::Toggle
    } else {
        SelectionMode::Replace
    }
}

#[cfg(test)]
mod folder_launch_tests {
    use super::*;
    #[test]
    fn restart_action_queues_without_spawning_during_input_dispatch() {
        let profile = tempfile::tempdir().unwrap();
        let mut app = crate::tests::test_shelf(profile.path());
        app.actions = true;
        app.run("restart".into(), &egui::Context::default());
        assert!(app.restart_pending);
        assert!(!app.actions);
        assert!(app.api.is_some());
    }
    #[test]
    fn external_folder_request_uses_existing_dispatcher_and_preserves_profile() {
        let profile = tempfile::tempdir().unwrap();
        let external = tempfile::tempdir().unwrap();
        let folder = external.path().join("папка & выбранная");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("untouched.txt"), b"synthetic").unwrap();
        let mut app = crate::tests::test_shelf(profile.path());
        app.launch_root = Some(profile.path().to_owned());
        app.actions = true;
        app.query = "stale search from another tab".into();
        katran::folder_launch::enqueue(profile.path(), &folder).unwrap();
        app.consume_launch_folders();
        assert_eq!(app.state["tab"], "folder");
        assert_eq!(
            PathBuf::from(app.state["folder_path"].as_str().unwrap()),
            folder.canonicalize().unwrap()
        );
        assert!(!app.actions);
        assert!(app.query.is_empty());
        crate::tests::drain_folder(&mut app);
        assert!(
            app.events.iter().any(|e| e["name"] == "untouched.txt"),
            "{:?}",
            app.events
        );
        let history = app.call(Command::FolderHistory {
            query: String::new(),
        });
        assert!(
            history["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["path"].as_str().map(PathBuf::from)
                    == Some(folder.canonicalize().unwrap()))
        );
        assert!(
            katran::folder_launch::take(profile.path())
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            std::fs::read(folder.join("untouched.txt")).unwrap(),
            b"synthetic"
        );
        let vanished = external.path().join("vanished");
        std::fs::create_dir(&vanished).unwrap();
        katran::folder_launch::enqueue(profile.path(), &vanished).unwrap();
        std::fs::remove_dir(&vanished).unwrap();
        app.consume_launch_folders();
        assert_eq!(
            PathBuf::from(app.state["folder_path"].as_str().unwrap()),
            folder.canonicalize().unwrap()
        );
        assert!(!app.message.is_empty());
        assert!(profile.path().join("index.sqlite3").exists());
        assert!(!folder.join("index.sqlite3").exists());
    }
}
impl Shelf {
    fn apply_tab_bar_command(&mut self, command: Command, ctx: &egui::Context) {
        let reorder_only = matches!(command, Command::MoveTab { .. });
        let previous_tab = self.state["tab"].clone();
        self.call(command);
        self.state = self.call(Command::Interaction);
        if self.state["tab"] != previous_tab {
            self.reset_shelf_search(ctx);
        }
        if !reorder_only && !self.show_preloaded_tab(ctx) {
            self.refresh();
        }
    }

    fn consume_launch_folders(&mut self) {
        let Some(root) = self.launch_root.clone() else {
            return;
        };
        match katran::folder_launch::take(&root) {
            Ok(requests) => {
                let received = requests.len();
                let mut opened = 0;
                for request in requests {
                    match request {
                        Ok(path) => {
                            if self.open_working_folder(path) {
                                opened += 1;
                            }
                        }
                        Err(error) => self.message = error,
                    }
                }
                if received > 0
                    && let Some(log) = &self.logger
                {
                    log.record("folder_launch",serde_json::json!({"received":received,"opened":opened,"failed":received-opened}));
                }
            }
            Err(error) => {
                self.message = if i18n::is_english() {
                    format!("Could not add folder: {error}")
                } else {
                    format!("Не удалось принять папку: {error}")
                }
            }
        }
    }
    fn video_background_tick(&mut self, ctx: &egui::Context) {
        if self.api.is_some() {
            self.video_visible = self.call(Command::WindowVisibility)["visible"] == true;
        }
        let active = self.video_play_hidden
            || (self.video_visible && !ctx.input(|i| i.viewport().minimized.unwrap_or(false)));
        // Headless GUI tests never start a real media process; decoder tests opt in separately.
        let active = active && !self.emoji_ai.enabled && !cfg!(test);
        let texture = self
            .video_background
            .tick(ctx, self.video_background_source.clone(), active);
        if let Some(id) = &self.video_background_id {
            theme_ui::set_video_texture(ctx, id, texture);
        }
        if let Some(error) = self.video_background.error() {
            self.message = if i18n::is_english() {
                format!("Video background: {error}")
            } else {
                format!("Видеофон: {error}")
            };
        }
    }
    fn stop_media_preview(&mut self) {
        if let Some(api) = self.api.as_mut() {
            self.media_preview.stop(&mut |command| {
                api.execute(Request {
                    api_version: 1,
                    request_id: "media-ui-stop".into(),
                    command,
                })
            });
        }
    }
    fn media_preview_target(&self) -> Option<media_preview_ui::Target> {
        if self.upscale.collection_open() {
            return self.collection_media_target();
        }
        let full = self.state["preview"].as_i64();
        let id = full.or_else(|| {
            (self.state["view"] == "details")
                .then(|| self.state["cursor"].as_i64())
                .flatten()
        });
        id.and_then(|id| self.events.iter().find(|e| e["id"] == id))
            .and_then(|event| media_preview_ui::target(event, &self.state, full.is_some()))
    }

    fn media_surface_visible(&self, ctx: &egui::Context) -> bool {
        self.video_visible
            && self.state["settings_open"] != true
            && !ctx.input(|i| i.viewport().minimized.unwrap_or(false))
    }

    fn media_preview_lifecycle(&mut self, ctx: &egui::Context) {
        let target = if self.media_surface_visible(ctx) {
            self.media_preview_target()
        } else {
            None
        };
        if let Some(api) = self.api.as_mut() {
            self.media_preview.sync(ctx, target, &mut |command| {
                api.execute(Request {
                    api_version: 1,
                    request_id: "media-ui-sync".into(),
                    command,
                })
            });
        }
    }
    fn media_pause_input(&mut self, ctx: &egui::Context) {
        if self.api.is_none()
            || !self.media_surface_visible(ctx)
            || self.non_collection_modal_owns_input()
            || search_or_text_edit_focused(ctx)
            || !ctx.input(|input| input.focused)
        {
            self.media_preview.cancel_frame_hold();
            return;
        }
        let Some(video) = self.media_preview_target() else {
            self.media_preview.cancel_frame_hold();
            return;
        };
        let video_shortcuts: Vec<_> = self
            .shortcuts
            .iter()
            .filter(|shortcut| {
                shortcut.id == "video_pause"
                    || (video.entry.is_none() && shortcut.id == "capture_video_frame")
            })
            .cloned()
            .collect();
        let video_action = shortcuts_ui::take_action_with_editing(ctx, &video_shortcuts, false);
        let seek = take_video_seek_keys(ctx);
        let hold = video_frame_hold_direction(ctx);
        self.media_preview_lifecycle(ctx);
        if let Some(id) = video_action.as_ref().filter(|_| video.entry.is_none()) {
            self.media_preview.cancel_frame_hold();
            self.run(id.clone(), ctx);
        }
        if let Some(api) = self.api.as_mut() {
            let mut call = |command| {
                api.execute(Request {
                    api_version: 1,
                    request_id: "media-ui-keys".into(),
                    command,
                })
            };
            if video_action.is_some() {
                self.media_preview.cancel_frame_hold();
                if video.entry.is_some() {
                    self.media_preview.toggle_pause(&mut call);
                }
            } else if let Some(delta) = seek {
                self.media_preview.cancel_frame_hold();
                self.media_preview.seek_by(delta, &mut call);
            } else {
                self.media_preview.handle_frame_hold(ctx, hold, &mut call);
            }
        }
        if video_action.is_some() || seek.is_some() || hold.is_some() {
            ctx.request_repaint();
        }
    }
    fn transfer_input_reserved(&self) -> bool {
        self.transfer_busy.as_ref().is_some_and(|busy| busy.active)
            || !self.pending_transfer_copies.is_empty()
    }
    /// Shared input ownership includes overlays before any early command handler.
    fn tag_menu_lifecycle(&mut self, ctx: &egui::Context) {
        if self.tag_menu.open
            && ctx.input(|i| {
                !i.focused
                    || i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::WindowFocused(false)))
            })
        {
            self.tag_menu.close(ctx);
        }
    }
    fn modal_owns_input(&self) -> bool {
        self.non_collection_modal_owns_input() || self.upscale.collection_open()
    }
    fn non_collection_modal_owns_input(&self) -> bool {
        self.transfer_input_reserved()
            || self.reader_controls_open()
            || self.sorting_input.is_open()
            || self.pods_ui.selector_open
            || self.pods_ui.category_open
            || self.shortcut_editor.is_some()
            || self.actions
            || self.audio_extract.open
            || self.upscale.open
            || self.open_apps.open
            || self.workspace.open
            || self.info.is_open()
            || self.pinned_ui.open
            || self.tag_menu.open
            || self.save
            || !self.pending_delete.is_empty()
    }
    fn toggle_search_focus(&mut self, ctx: &egui::Context) {
        let search = egui::Id::new("shelf-search");
        if ctx.memory(|m| m.has_focus(search)) {
            ctx.memory_mut(|m| m.surrender_focus(search));
        } else {
            ctx.memory_mut(|m| m.request_focus(search));
        }
        self.actions = false;
        ctx.request_repaint();
    }
    fn paint_transfer_busy(&mut self, ctx: &egui::Context) {
        let Some(busy) = self.transfer_busy.as_mut() else {
            return;
        };
        if !busy.active
            && busy
                .visible_since
                .is_none_or(|shown| shown.elapsed() >= Duration::from_millis(200))
        {
            self.transfer_busy = None;
            return;
        }
        if !busy.show_due() {
            return;
        }
        let shown = *busy.visible_since.get_or_insert_with(Instant::now);
        let rect = ctx.content_rect();
        let layer = egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("transfer-busy-scrim"),
        );
        ctx.layer_painter(layer)
            .rect_filled(rect, 0.0, Color32::from_black_alpha(28));
        let width = rect.width().clamp(0.0, 360.0);
        let card_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(width, 62.0));
        let mut ui = egui::Ui::new(
            ctx.clone(),
            egui::Id::new("transfer-busy-card"),
            egui::UiBuilder::new().layer_id(layer).max_rect(card_rect),
        );
        action_row::popup_frame(ctx).show(&mut ui, |ui| {
            ui.set_min_width((width - 24.0).max(0.0));
            ui.horizontal_centered(|ui| {
                ui.add(egui::Spinner::new().size(18.0));
                ui.label(busy.kind.label());
            });
        });
        busy.painted = true;
        if busy.active {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else {
            ctx.request_repaint_after(Duration::from_millis(200).saturating_sub(shown.elapsed()));
        }
    }
    fn configure_pods_font(&mut self, settings: &Value) {
        if let Some(font_id) = settings["emoji_font"].as_str()
            && self.pods_ui.font_selection() != Some(font_id)
        {
            let font_id = font_id.to_owned();
            let resolved = self.call(Command::ResolveEmojiFont {
                id: font_id.clone(),
            });
            let available = resolved["available"] == true;
            let path = if available {
                resolved["path"].as_str().map(PathBuf::from)
            } else {
                None
            };
            let error = (!available).then(|| {
                let label = resolved["label"].as_str().unwrap_or(&font_id);
                if i18n::is_english() {
                    format!("Emoji font {label} unavailable; using the system font.")
                } else {
                    format!("Шрифт эмодзи {label} недоступен; используется системный.")
                }
            });
            if let Some(error) = &error {
                self.message = error.clone();
            }
            self.pods_ui.configure_font(font_id, path, error);
        }
    }
    fn render(&mut self, root: &mut egui::Ui) {
        let ctx = root.ctx().clone();
        self.startup_visuals
            .upload(&ctx, &mut self.images, &mut self.pods_ui);
        self.save_notion_reader_copy(&ctx);
        if self.transfer_input_reserved() {
            root.disable();
        }
        if self.api.is_some() {
            let settings = self.call(Command::GetSettings);
            self.gallery_entrance.style =
                serde_json::from_value(settings["gallery_reveal"].clone()).unwrap_or_default();
            self.gallery_entrance.duration_ms = settings["gallery_reveal_ms"]
                .as_u64()
                .unwrap_or(350)
                .clamp(100, 600) as u16;
            let ui_font = serde_json::from_value(settings["ui_font"].clone()).unwrap_or_default();
            ui_fonts::apply(&ctx, ui_font);
            i18n::set(if settings["language"] == "en" {
                katran::settings::Language::English
            } else {
                katran::settings::Language::Russian
            });
            self.search_keyboard_only = settings["search_keyboard_only"] == true;
            self.link_cards
                .set_online(settings["link_favicons_online"] == true);
            self.experimental_glass_tabs = settings["theme"]["experimental_glass_tabs"] == true
                && settings["theme"]["preset"] == "blue_experimental";
            self.configure_pods_font(&settings);
            if let Ok(theme) =
                serde_json::from_value::<katran::theme::ThemePreferences>(settings["theme"].clone())
            {
                self.video_play_hidden = theme.video_play_hidden;
                if self.glass_active
                    && (!theme.glass || theme.preset != katran::theme::Preset::BlueExperimental)
                {
                    let _ = window_material::apply(self.native_window as isize, false);
                    self.glass_active = false;
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new("native-glass-active"), false));
                    theme_ui::reset(&ctx);
                }
                if let Some(id) = &theme.custom_background
                    && !theme_ui::custom_cached(&ctx, id)
                {
                    let background = self.call(Command::GetThemeBackground { id: id.clone() });
                    if let Some(path) = background["path"].as_str()
                        && let Err(error) =
                            theme_ui::load_custom(&ctx, id, std::path::Path::new(path))
                    {
                        self.message = error;
                    }
                }
                theme_ui::apply(&ctx, &theme);
                let wanted = if theme.preset == katran::theme::Preset::BlueExperimental {
                    theme.active_video().map(str::to_owned)
                } else {
                    None
                };
                if self.video_background_id != wanted
                    || self
                        .video_background_source
                        .as_ref()
                        .is_some_and(|source| source.smooth_loop != theme.video_seam_smoothing)
                {
                    if self.video_background_id != wanted
                        && let Some(old) = &self.video_background_id
                    {
                        theme_ui::set_video_texture(&ctx, old, None);
                    }
                    self.video_background_id = wanted.clone();
                    self.video_background_source = None;
                    if let Some(id) = wanted {
                        let video = self.call(Command::GetVideoBackground { id });
                        if let (Some(path), Some(width), Some(height)) = (
                            video["path"].as_str(),
                            video["width"].as_u64(),
                            video["height"].as_u64(),
                        ) {
                            self.video_background_source = Some(video_background_ui::VideoSource {
                                path: PathBuf::from(path),
                                width: u32::try_from(width).unwrap_or(0),
                                height: u32::try_from(height).unwrap_or(0),
                                smooth_loop: theme.video_seam_smoothing,
                                duration_ms: video["duration"]
                                    .as_f64()
                                    .filter(|s| s.is_finite() && *s > 0.0 && *s <= 120.0)
                                    .map(|s| (s * 1000.0).ceil() as u32)
                                    .unwrap_or(0),
                            });
                        }
                    }
                    ctx.request_repaint();
                }
            }
        }
        theme_ui::background(&ctx, ctx.content_rect());
        self.resident_close_requested(&ctx);
        input_log::record(&ctx, self.logger.as_ref());
        if self.api.is_some() {
            self.state = self.call(Command::Interaction);
        }
        self.notion_database_sync(&ctx);
        if self.state["tab"] == "pages"
            && ctx.input(|input| {
                input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::WindowFocused(true)))
            })
        {
            self.refresh();
        }
        self.reader_input(&ctx);
        self.shelf_search_input(&ctx);
        self.emoji_ai_input(&ctx);
        self.emoji_ai_tick(&ctx);
        self.poll_preloaded_tab(&ctx);
        if self.api.is_some() && self.state["tab"] == "pods" && self.state["emoji_catalogue"] == true
            && !self.emoji_ai.enabled
            && (self.pods_ui.category_open || (!self.modal_owns_input() && self.state["preview"].is_null() && !ctx.egui_wants_keyboard_input() && !search_or_text_edit_focused(&ctx)))
            && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key, physical_key, pressed: true, repeat: false, modifiers, .. } if physical_key.unwrap_or(*key) == egui::Key::Backslash && modifiers.shift && !modifiers.ctrl && !modifiers.alt && !modifiers.mac_cmd))) {
            ctx.input_mut(shortcuts_ui::discard);
            if self.pods_ui.category_open { self.pods_ui.category_open = false; }
            else { self.open_emoji_categories(); }
        }
        if self.api.is_some()
            && self.state["tab"] == "pods"
            && !self.modal_owns_input()
            && self.state["preview"].is_null()
            && !ctx.egui_wants_keyboard_input()
            && !search_or_text_edit_focused(&ctx)
        {
            let action = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key {
                        key,
                        physical_key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } if physical_key.unwrap_or(*key) == egui::Key::Backslash
                        && !modifiers.alt
                        && !modifiers.shift
                        && !modifiers.mac_cmd =>
                    {
                        Some(modifiers.ctrl)
                    }
                    _ => None,
                })
            });
            if let Some(selector) = action {
                ctx.input_mut(shortcuts_ui::discard);
                if selector {
                    self.pods_ui.selector_open = true;
                } else {
                    let enabled = self.state["emoji_catalogue"] != true;
                    self.state = self.call(Command::SetEmojiCatalogue { enabled });
                    self.query.clear();
                    self.loaded_query.clear();
                    self.events.clear();
                    self.refresh();
                }
            }
        }
        let sort_allowed = !self.pods_ui.category_open
            && self.shortcut_editor.is_none()
            && !self.actions
            && !self.open_apps.open
            && !self.workspace.open
            && !self.info.is_open()
            && !self.pinned_ui.open
            && !self.tag_menu.open
            && !self.save
            && self.pending_delete.is_empty()
            && self.state["preview"].is_null()
            && !ctx.memory(|m| m.has_focus(egui::Id::new("shelf-search")))
            && (self.sorting_input.is_open() || !ctx.egui_wants_keyboard_input())
            && !(self.api.is_none() && self.busy_text_editing);
        self.sorting_input
            .set_tags_allowed(!matches!(self.state["tab"].as_str(), Some("folder")));
        let notion_sort = self.notion_database_active();
        self.sorting_input.set_notion_context(notion_sort);
        if let Some(action) = self.sorting_input.take(&ctx, sort_allowed) {
            self.pending_sort = Some(action);
        }
        if !self.sorting_input.is_open() && !self.pods_ui.category_open {
            self.overlay_escape(&ctx);
        }

        if self.api.is_some()
            && !self.pods_ui.category_open
            && !self.info.is_open()
            && !self.tag_menu.open
        {
            if !self.sorting_input.is_open() {
                self.pinned_input(&ctx);
            }
            self.pinned_tick(&ctx);
            if !self.pinned_ui.open && !self.sorting_input.is_open() {
                self.workspace_input(&ctx);
            }
            self.workspace_tick(&ctx);
        }
        if self.api.is_none()
            && self.job.is_some()
            && self.shortcut_editor.is_none()
            && !self.busy_text_editing
            && !self.actions
            && !self.sorting_input.is_open()
            && !self.open_apps.open
            && !self.workspace.open
            && !self.info.is_open()
            && !self.pinned_ui.open
            && !self.tag_menu.open
            && !self.save
            && self.pending_delete.is_empty()
        {
            let copy_shortcuts: Vec<_> = self
                .shortcuts
                .iter()
                .filter(|shortcut| shortcut.id == "copy")
                .cloned()
                .collect();
            if shortcuts_ui::take_action(&ctx, &copy_shortcuts).is_some() {
                self.copy_request(&ctx);
            }
        }
        if self.api.is_some() {
            self.state = self.call(Command::Interaction);
            self.shortcuts =
                serde_json::from_value(self.call(Command::Shortcuts)).unwrap_or_default();
            self.direct_transfer_input(&ctx);
        }
        self.media_pause_input(&ctx);
        let search_id = egui::Id::new("shelf-search");
        let focused_id = ctx.memory(|m| m.focused());
        let other_text_editing = focused_id
            .is_some_and(|id| id != search_id && egui::TextEdit::load_state(&ctx, id).is_some());
        if self.api.is_some() && !self.modal_owns_input() && !other_text_editing {
            let search_binding: Vec<_> = self
                .shortcuts
                .iter()
                .filter(|s| s.id == "shelf_search")
                .cloned()
                .collect();
            let search_focused = ctx.memory(|m| m.has_focus(search_id));
            if shortcuts_ui::take_modified_action(&ctx, &search_binding, search_focused).is_some() {
                if self.emoji_ai.enabled {
                    self.emoji_ai_leave();
                    self.query.clear();
                    self.loaded_query.clear();
                    self.refresh();
                    ctx.memory_mut(|memory| memory.request_focus(search_id));
                } else {
                    self.toggle_search_focus(&ctx);
                }
            }
        }
        if self.api.is_some()
            && !self.modal_owns_input()
            && self.state["tab"] != "folder"
            && self.state["preview"].is_null()
            && !ctx.egui_wants_keyboard_input()
            && !search_or_text_edit_focused(&ctx)
            && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key, physical_key, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none() && physical_key.unwrap_or(*key) == egui::Key::Slash)))
        {
            ctx.input_mut(shortcuts_ui::discard);
            self.open_tag_menu();
        }
        let tab_input_allowed = !self.pods_ui.selector_open
            && !self.pods_ui.category_open
            && self.shortcut_editor.is_none()
            && !self.actions
            && !self.open_apps.open
            && !self.workspace.open
            && !self.info.is_open()
            && !self.pinned_ui.open
            && !self.tag_menu.open
            && !self.save
            && self.pending_delete.is_empty();
        if tab_input_allowed && !self.sorting_input.is_open() {
            let search_focused = ctx.memory(|m| m.has_focus(search_id));
            if !search_focused && ctx.input_mut(|i| i.events.iter().any(|event| matches!(event, egui::Event::Key {key:egui::Key::Tab,pressed:true,modifiers,..} if *modifiers == egui::Modifiers::NONE)) && i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
                self.pending_tab_action = Some("tab_toggle".into());
                if let Some(id) = ctx.memory(|m| m.focused()) {
                    ctx.memory_mut(|m| m.surrender_focus(id));
                }
            } else {
                let tabs: Vec<_> = self
                    .shortcuts
                    .iter()
                    .filter(|s| {
                        s.id.starts_with("tab_position_")
                            || matches!(
                                s.id.as_str(),
                                "all" | "images" | "screenshots" | "downloads" | "text" | "links" | "tables" | "pods" | "pages" | "files" | "desktop" | "translate" | "tab_previous" | "tab_next"
                            )
                    })
                    .cloned()
                    .collect();
                if let Some(action) = shortcuts_ui::take_modified_action(&ctx, &tabs, search_focused) {
                    self.pending_tab_action = Some(action);
                }
            }
        }
        if self.api.is_none()
            && self.job.is_some()
            && self.shortcut_editor.is_none()
            && !self.busy_text_editing
            && !self.actions
            && !self.sorting_input.is_open()
            && !self.open_apps.open
            && !self.workspace.open
            && !self.info.is_open()
            && !self.pinned_ui.open
            && !self.tag_menu.open
            && !self.save
            && self.pending_delete.is_empty()
            && self.state["preview"].is_null()
        {
            let density: Vec<_> = self
                .shortcuts
                .iter()
                .filter(|s| s.id == "density_more" || s.id == "density_less")
                .cloned()
                .collect();
            if let Some(action) = shortcuts_ui::take_action_with_editing(&ctx, &density, false) {
                self.pending_density.push(action);
            }
        }
        if self.overlay_ui.animation.take_hidden() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        self.finish_job();
        self.audio_extract_ui(&ctx);
        self.upscale_ui(&ctx);
        if let Some(receiver) = self.files_picker.as_ref() {
            match receiver.try_recv() {
                Ok(Ok(Some(paths))) => {
                    self.files_picker = None;
                    if !paths.is_empty() {
                        self.pending_file_pick = Some(paths);
                    }
                }
                Ok(Ok(None)) => self.files_picker = None,
                Ok(Err(error)) => {
                    self.files_picker = None;
                    self.message = error;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.files_picker = None;
                    self.message = i18n::tr(
                        "Не удалось получить выбранные файлы",
                        "Could not get selected files",
                    )
                    .into();
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(200));
                }
            }
        }
        if self.api.is_some()
            && self.job.is_none()
            && let Some(paths) = self.pending_file_pick.take()
            && !self.start_job(
                Command::AddFiles {
                    paths: paths.clone(),
                },
                false,
                ctx.clone(),
            )
        {
            self.pending_file_pick = Some(paths);
        }
        self.preview_warmup_tick(&ctx);
        if self.api.is_some() {
            self.open_apps_tick(&ctx);
        }
        if self.api.is_some() && !self.transfer_input_reserved() {
            for action in std::mem::take(&mut self.pending_density) {
                self.run(action, &ctx);
            }
        }
        if self.api.is_some()
            && (!self.transfer_input_reserved()
                || self.pending_tab_action.as_deref() == Some("transfer_copy"))
            && let Some(action) = self.pending_tab_action.take()
        {
            self.run(action, &ctx);
        }
        if self.api.is_some()
            && !self.transfer_input_reserved()
            && let Some(action) = self.pending_sort.take()
        {
            self.run(action, &ctx);
        }
        if self.native_drag.is_some() {
            ctx.request_repaint();
        }
        if self.api.is_some()
            && self.job.is_none()
            && let Some(command) = self.take_queued_copy()
        {
            self.start_job(command, false, ctx.clone());
        }
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect::<Vec<_>>()
        });
        self.pending_drops.extend(dropped);
        if self.api.is_some() && self.job.is_none() && !self.pending_drops.is_empty() {
            let path = self.pending_drops.remove(0);
            let command = if katran::file_types::is_native_image(&path) {
                Command::IngestPath {
                    path,
                    source: "drop".into(),
                }
            } else {
                Command::AddFiles { paths: vec![path] }
            };
            self.start_job(command, false, ctx.clone());
        }
        if self.api.is_some() {
            // The settings viewport has its own keyboard focus. Keep an exit
            // route on the main shelf when the user returns here first.
            if self.state["settings_open"] == true
                && self.shortcut_editor.is_none()
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Comma))
            {
                self.state = self.call(Command::CloseSettings);
                ctx.request_repaint_of(egui::ViewportId::from_hash_of("katran-settings"));
            }
            if let Some(editor) = self.shortcut_editor.as_mut()
                && let Some(intent) = editor.input(&ctx)
                && self
                    .api
                    .as_mut()
                    .is_some_and(|api| shortcuts_ui::apply(api, editor, intent))
            {
                self.shortcut_editor = None;
            }
            if self.shortcut_editor.is_none()
                && !self.pods_ui.selector_open
                && !self.pods_ui.category_open
                && !self.workspace.open
                && !self.info.is_open()
                && !self.pinned_ui.open
                && !self.tag_menu.open
                && !self.save
                && self.pending_delete.is_empty()
            {
                self.shortcuts =
                    serde_json::from_value(self.call(Command::Shortcuts)).unwrap_or_default();
                let catalogue: Vec<_> = self
                    .shortcuts
                    .iter()
                    .filter(|s| {
                        (!self.actions || s.id == "settings")
                            && !matches!(
                                s.id.as_str(),
                                "folder_favorites"
                                    | "folder_history"
                                    | "folder_standard"
                                    | "video_pause"
                                    | "capture_video_frame"
                                    | "collection_fullscreen"
                            )
                            && (!self.open_apps.open || s.id == "open_with")
                            && (s.id != "copy" || !self.notion_reader_active())
                            && (s.id != "toggle_pinned_view"
                                || (self.state["preview"].is_null()
                                    && !ctx.egui_wants_keyboard_input()
                                    && !search_or_text_edit_focused(&ctx)))
                    })
                    .cloned()
                    .collect();
                if !self.sorting_input.is_open()
                    && let Some(id) = shortcuts_ui::take_action(&ctx, &catalogue)
                {
                    self.run(id, &ctx);
                }
            }
        }
        if self.api.is_some() {
            if !self.pods_ui.selector_open
                && !self.pods_ui.category_open
                && !self.open_apps.open
                && !self.workspace.open
                && !self.info.is_open()
                && !self.pinned_ui.open
                && !self.tag_menu.open
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::K))
            {
                self.actions = !self.actions;
                self.focus_actions = self.actions;
                self.action_query.clear();
                self.action_selected = 0;
                ctx.data_mut(|data| {
                    data.remove::<egui::Pos2>(egui::Id::new("item-actions-anchor"))
                });
            }
            if self.shortcut_editor.is_none()
                && !self.pods_ui.selector_open
                && !self.pods_ui.category_open
                && !self.open_apps.open
                && !self.workspace.open
                && !self.info.is_open()
                && !self.pinned_ui.open
                && !self.tag_menu.open
                && (self.actions || !self.upscale.collection_open())
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                if !self.pending_delete.is_empty() {
                    self.pending_delete.clear();
                } else if self.actions {
                    self.actions = false;
                } else if self.save {
                    self.save = false;
                } else if self.state["preview"].is_null()
                    && !ctx.egui_wants_keyboard_input()
                    && self.state["selected"]
                        .as_array()
                        .is_some_and(|selected| !selected.is_empty())
                {
                    self.state = self.call(Command::ClearSelection);
                } else {
                    self.call(Command::ClosePreview);
                }
            }
        }
        if self.api.is_none() {
            root.disable();
            // Busy commands keep their layout and paint; the status message
            // communicates progress without dimming the source of a drag.
            root.set_opacity(1.0);
        }
        self.state = self.call(Command::Interaction);
        #[cfg(test)]
        ctx.data_mut(|data| {
            data.remove::<egui::Rect>(egui::Id::new("test-emoji-mode-bar-rect"));
            data.remove::<egui::Rect>(egui::Id::new("test-emoji-load-more-rect"));
            data.remove::<egui::Rect>(egui::Id::new("test-search-rect"));
            data.remove::<egui::Rect>(egui::Id::new("test-tabs-rect"));
        });
        let _header = egui::Panel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(theme_ui::color(
                        &ctx,
                        theme_ui::Role::Background,
                        Color32::TRANSPARENT,
                    ))
                    .inner_margin(12),
            )
            .show(root, |ui| {
                theme_ui::decorate(ui, ui.max_rect());
                if theme_ui::compact_header(&ctx) {
                    let (_, drag) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 8.0),
                        egui::Sense::drag(),
                    );
                    if drag.drag_started() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                } else {
                    ui.horizontal(|ui| {
                        let (rect, r) = ui.allocate_exact_size(
                            egui::vec2((ui.available_width() - 42.0).max(20.0), 26.0),
                            egui::Sense::click_and_drag(),
                        );
                        ui.painter().text(
                            rect.left_center(),
                            egui::Align2::LEFT_CENTER,
                            BUILD_LABEL,
                            egui::FontId::proportional(13.0),
                            Color32::from_gray(180),
                        );
                        if r.drag_started() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                        if ui.button("×").clicked() {
                            self.close_or_hide(&ctx);
                        }
                    });
                }
                // Search retains the full header width in every shelf mode.
                let shelf_search_hint = if self.notion_database_active() {
                    i18n::tr("Название страницы в базе…", "Page title in database…")
                } else {
                    i18n::tr("Поиск на полке…", "Search shelf…")
                };
                if self.search_keyboard_only
                    && !self.emoji_ai.enabled
                    && !ctx.memory(|m| m.has_focus(search_id))
                {
                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 31.0),
                        egui::Sense::drag(),
                    );
                    #[cfg(test)]
                    ctx.data_mut(|data| data.insert_temp(egui::Id::new("test-search-rect"), rect));
                    ui.painter().text(
                        rect.left_center(),
                        egui::Align2::LEFT_CENTER,
                        if self.query.is_empty() {
                            shelf_search_hint
                        } else {
                            &self.query
                        },
                        egui::FontId::proportional(22.0),
                        Color32::from_gray(145),
                    );
                    if response.drag_started() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    response.on_hover_text(i18n::tr(
                        "Ctrl+T — включить поиск",
                        "Ctrl+T — activate search",
                    ));
                } else {
                    let hint = if self.emoji_ai.enabled {
                        i18n::tr("Поиск эмодзи с ИИ…", "Search emoji with AI…")
                    } else {
                        shelf_search_hint
                    };
                    let search = ui.add(
                        ui_foundation::text_field(egui::TextEdit::singleline(&mut self.query))
                            .id(search_id)
                            .hint_text(hint)
                            .font(egui::FontId::proportional(22.0))
                            .frame(egui::Frame::NONE)
                            .margin(egui::Margin::symmetric(4, 2))
                            .min_size(egui::Vec2::ZERO)
                            .vertical_align(egui::Align::Min)
                            .desired_width(ui.available_width()),
                    );
                    #[cfg(test)]
                    ctx.data_mut(|data| {
                        data.insert_temp(egui::Id::new("test-search-rect"), search.rect)
                    });
                    if self.emoji_ai.enabled {
                        let accent = theme_ui::color(
                            &ctx,
                            theme_ui::Role::Accent,
                            Color32::from_rgb(171, 122, 250),
                        );
                        ui.painter().rect_stroke(
                            search.rect.expand(3.0),
                            8.0,
                            egui::Stroke::new(1.5, accent),
                            egui::StrokeKind::Outside,
                        );
                    }
                    if search.changed() {
                        self.shelf_search_edited();
                        if self.notion_database_active() {
                            ctx.request_repaint();
                        }
                    }
                }
                self.submit_shelf_search(&ctx);
                if self.api.is_some() {
                    let tabs = self.call(Command::Tabs);
                    let text_enabled = tabs["tabs"].as_array().is_some_and(|tabs| {
                        tabs.iter()
                            .any(|tab| tab["tab"] == "text" && tab["enabled"] == true)
                    });
                    let link_enabled = tabs["tabs"].as_array().is_some_and(|tabs| {
                        tabs.iter()
                            .any(|tab| tab["tab"] == "links" && tab["enabled"] == true)
                    });
                    let markdown_preview = self.state["preview"]
                        .as_i64()
                        .or_else(|| {
                            (self.state["view"] == "details")
                                .then(|| self.state["cursor"].as_i64())
                                .flatten()
                        })
                        .is_some_and(|id| {
                            self.events.iter().any(|event| {
                                event["id"] == id
                                    && event["name"].as_str().is_some_and(|name| {
                                        katran::file_types::is_markdown(std::path::Path::new(name))
                                    })
                            })
                        });
                    self.text_preview.set_enabled(
                        text_enabled
                            || self.state["tab"] == "pages"
                            || link_enabled
                            || markdown_preview
                            || tabs["tabs"].as_array().is_some_and(|tabs| {
                                tabs.iter()
                                    .any(|tab| tab["tab"] == "pods" && tab["enabled"] == true)
                            }),
                    );
                    let tables_enabled = tabs["tabs"].as_array().is_some_and(|tabs| {
                        tabs.iter()
                            .any(|tab| tab["tab"] == "tables" && tab["enabled"] == true)
                    });
                    self.table_preview
                        .set_enabled(tables_enabled || self.state["view"] == "details");
                    if let Ok(order) = serde_json::from_value(tabs["visible_tabs"].clone()) {
                        self.tab_order = order;
                    }
                }
                #[cfg(test)]
                let tab_top = ui.cursor().top();
                if let Some(command) = tab_bar::show_with_glass(
                    ui,
                    &self.tab_order,
                    &self.state["tab"],
                    self.api.is_some(),
                    self.experimental_glass_tabs,
                ) {
                    self.apply_tab_bar_command(command, &ctx);
                }
                #[cfg(test)]
                ctx.data_mut(|data| {
                    data.insert_temp(
                        egui::Id::new("test-tabs-rect"),
                        egui::Rect::from_min_max(
                            egui::pos2(ui.min_rect().left(), tab_top),
                            egui::pos2(ui.max_rect().right(), ui.cursor().top()),
                        ),
                    )
                });
                let emoji_catalogue =
                    self.state["tab"] == "pods" && self.state["emoji_catalogue"] == true;
                if emoji_catalogue {
                    let more_available = if self.emoji_ai.enabled {
                        self.emoji_ai.next_offset.is_some() && !self.emoji_ai.loading
                    } else {
                        self.next_cursor.is_some() || self.preloaded_has_more
                    };
                    let bar = special_mode_bar::show(ui, |ui| {
                        if self.emoji_ai.model_missing {
                            ui.weak(i18n::tr(
                                "Модель не установлена — см. docs/emoji-ai.md",
                                "Model missing — see docs/emoji-ai.md",
                            ));
                        } else if self.emoji_ai.loading {
                            special_mode_bar::loading_dots(
                                ui,
                                i18n::tr("ИИ ищет", "AI searching"),
                                ctx.input(|input| input.time),
                            );
                        } else if self.emoji_ai.enabled
                            && self.emoji_ai.submitted_query.as_deref() != Some(self.query.as_str())
                        {
                            ui.weak(i18n::tr("Enter — начать поиск", "Enter — search"));
                        } else {
                            let more = special_mode_bar::action(
                                ui,
                                i18n::tr("Загрузить ещё", "Load more"),
                                None,
                                more_available,
                                false,
                                140.0,
                            );
                            #[cfg(test)]
                            ctx.data_mut(|d| {
                                d.insert_temp(egui::Id::new("test-emoji-load-more-rect"), more.rect)
                            });
                            if more.clicked() {
                                if self.preloaded_has_more {
                                    self.preloaded_has_more = false;
                                    self.refresh();
                                }
                                self.load_more();
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.emoji_ai.enabled {
                                let response = special_mode_bar::action(
                                    ui,
                                    i18n::tr("ИИ · все категории", "AI · all categories"),
                                    None,
                                    true,
                                    true,
                                    190.0,
                                );
                                if response.clicked() {
                                    self.emoji_ai_leave();
                                    self.query.clear();
                                    self.loaded_query.clear();
                                    self.refresh();
                                }
                                return;
                            }
                            let label = self.state["emoji_category"]
                                .as_str()
                                .unwrap_or(i18n::tr("Все категории", "All Categories"));
                            let response = special_mode_bar::action(
                                ui,
                                label,
                                Some(emoji_categories_ui::group_icon(
                                    self.state["emoji_category"].as_str(),
                                )),
                                true,
                                self.pods_ui.category_open,
                                180.0,
                            );
                            ctx.data_mut(|d| {
                                d.insert_temp(
                                    egui::Id::new("emoji-category-button-rect"),
                                    response.rect,
                                )
                            });
                            if response.clicked() && !self.modal_owns_input() {
                                self.open_emoji_categories();
                            }
                            let ai = special_mode_bar::action(
                                ui,
                                i18n::tr("Поиск с ИИ", "AI search"),
                                Some(egui_lucide::Lucide::Sparkles),
                                true,
                                false,
                                160.0,
                            );
                            #[cfg(test)]
                            ctx.data_mut(|d| {
                                d.insert_temp(egui::Id::new("emoji-ai-button-rect"), ai.rect)
                            });
                            if ai.clicked() && !self.modal_owns_input() {
                                self.emoji_ai_activate(&ctx);
                            }
                        });
                    });
                    #[cfg(not(test))]
                    let _ = bar;
                    #[cfg(test)]
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::new("test-emoji-mode-bar-rect"), bar.response.rect)
                    });
                } else if (self.next_cursor.is_some() || self.preloaded_has_more)
                    && ui.button(i18n::tr("Загрузить ещё", "Load more")).clicked()
                {
                    if self.preloaded_has_more {
                        self.preloaded_has_more = false;
                        self.refresh();
                    }
                    self.load_more();
                }
            });
        #[cfg(test)]
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new("test-header-rect"), _header.response.rect)
        });
        let _footer = egui::Panel::bottom("footer")
            .exact_size(34.0)
            .frame(
                egui::Frame::new()
                    .fill(theme_ui::footer_fill(&ctx, Color32::from_rgb(54, 54, 58)))
                    .inner_margin(egui::Margin::symmetric(8, 2)),
            )
            .show(root, |ui| {
                ui.horizontal_centered(|ui| {
                    self.info_bar(ui);
                    if self.state["emoji_catalogue"] == true
                        && let Some(total) = self.pods_ui.category_total
                    {
                        ui.weak(format!("{total} emoji"));
                    }
                    if self.state["tab"] == "pods" {
                        ui.weak(if self.emoji_ai.enabled {
                            i18n::tr("Поиск эмодзи с ИИ", "Emoji AI search")
                        } else if self.state["emoji_catalogue"] == true {
                            i18n::tr("Все emoji", "All emoji")
                        } else {
                            i18n::tr("Мои Pods", "My Pods")
                        });
                    }
                    let selected = self.state["selected"].as_array().map_or(0, Vec::len);
                    if selected > 0 {
                        ui.weak(if i18n::is_english() {
                            format!("{selected} selected")
                        } else {
                            format!("{selected} выбрано")
                        });
                    }
                    if self.state["tab"] == "files" {
                        let picking = self.files_picker.is_some();
                        if ui
                            .add_enabled(
                                !picking,
                                egui::Button::new(i18n::tr("＋ Файлы", "＋ Files")),
                            )
                            .clicked()
                        {
                            match files_file_picker::start_pick_files() {
                                Ok(receiver) => self.files_picker = Some(receiver),
                                Err(error) => self.message = error,
                            }
                        }
                    }
                    let hint_left = ui.cursor().left();
                    let mut hint_right = hint_left;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let response = ui_style::actions_button(ui, self.actions);
                        ctx.data_mut(|data| {
                            data.insert_temp(egui::Id::new("actions-button-rect"), response.rect)
                        });
                        if response.clicked() {
                            ctx.data_mut(|data| {
                                data.remove::<egui::Pos2>(egui::Id::new("item-actions-anchor"))
                            });
                            self.actions = !self.actions;
                            self.focus_actions = self.actions;
                            self.action_query.clear();
                        }
                        let tags = ui_style::status_icon(
                            ui,
                            egui_lucide::Lucide::Tag,
                            i18n::tr("Теги · / ", "Tags · / "),
                        );
                        ctx.data_mut(|d| {
                            d.insert_temp(egui::Id::new("tags-button-rect"), tags.rect)
                        });
                        if tags.clicked()
                            && self.api.is_some()
                            && self.state["tab"] != "folder"
                            && self.state["preview"].is_null()
                            && !self.modal_owns_input()
                        {
                            self.actions = false;
                            self.sorting_input.close();
                            self.open_tag_menu();
                        }
                        let sort = ui_style::status_icon(
                            ui,
                            egui_lucide::Lucide::ArrowUpDown,
                            i18n::tr("Сортировка · запятая", "Sort · comma"),
                        );
                        ctx.data_mut(|d| {
                            d.insert_temp(egui::Id::new("sorting-button-rect"), sort.rect)
                        });
                        hint_right = sort.rect.left() - 8.0;
                        if sort.clicked() {
                            self.actions = false;
                            self.sorting_input.open();
                        }
                    });
                    if let Some(hint) = preview_hints::text(&self.state, &self.events) {
                        let region = egui::Rect::from_min_max(
                            egui::pos2(hint_left, ui.max_rect().top()),
                            egui::pos2(hint_right.max(hint_left), ui.max_rect().bottom()),
                        );
                        preview_hints::paint(ui, region, hint);
                    }
                });
            });
        #[cfg(test)]
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new("test-footer-rect"), _footer.response.rect)
        });
        if self.state["tab"] == "folder" && !self.notion_database_active() {
            if self.state["folder_path"].is_null() {
                self.events.clear();
                self.next_cursor = None;
            } else if self.folder_page_job.is_none()
                && self.job.is_none()
                && self
                    .workspace
                    .last_refresh
                    .is_none_or(|last| last.elapsed() >= Duration::from_secs(1))
            {
                self.workspace.last_refresh = Some(Instant::now());
                self.refresh();
            }
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        self.refresh_tag_materials();
        if self.notion_folder_restoring() {
            self.notion_database_sync(&ctx);
        }
        self.media_preview_lifecycle(&ctx);
        let visible = self.events.clone();
        self.state = self.call(Command::SetVisible {
            ids: visible.iter().filter_map(|e| e["id"].as_i64()).collect(),
        });
        if let Some(serial) = self.state["selection_reset_serial"].as_u64()
            && serial != self.selection_reset_serial
        {
            self.selection_reset_serial = serial;
            self.scroll = true;
        }
        let gallery = self.state["view"] == "gallery";
        let compact = gallery && matches!(self.state["tab"].as_str(), Some("pods" | "links"));
        if self.api.is_some() {
            let settings = self.call(Command::GetSettings);
            let tab = self.state["tab"].as_str().unwrap_or("images");
            let profile = &settings["tab_preferences"][tab];
            self.gallery_columns = profile["gallery_columns"]
                .as_u64()
                .or_else(|| settings["gallery_columns"].as_u64())
                .unwrap_or(4)
                .clamp(1, 12) as u8;
            self.stream_rows = profile["stream_rows"]
                .as_u64()
                .or_else(|| settings["stream_rows"].as_u64())
                .unwrap_or(3)
                .clamp(1, 12) as u8;
            let compact_columns = profile["compact_columns"]
                .as_u64()
                .unwrap_or(9)
                .clamp(1, 12) as u8;
            self.pods_columns = if tab == "pods" {
                compact_columns
            } else {
                settings["pods_columns"].as_u64().unwrap_or(9).clamp(1, 12) as u8
            };
            self.links_columns = if tab == "links" {
                compact_columns
            } else {
                settings["links_columns"].as_u64().unwrap_or(9).clamp(1, 12) as u8
            };
        }
        let columns = if compact {
            let desired = if self.state["tab"] == "pods" {
                self.pods_columns
            } else {
                self.links_columns
            };
            katran::compact_layout::compact_layout(
                root.available_width() - 46.0,
                usize::from(desired),
                gallery_card::GAP,
                48.0,
                f32::INFINITY,
            )
            .columns
        } else if gallery {
            effective_gallery_columns(root.available_width() - 40.0, self.gallery_columns)
        } else {
            1
        };
        if self.api.is_some()
            && !self.pods_ui.selector_open
            && !self.pods_ui.category_open
            && !self.actions
            && !self.sorting_input.is_open()
            && !self.open_apps.open
            && !self.workspace.open
            && !self.info.is_open()
            && !self.pinned_ui.open
            && !self.tag_menu.open
            && !self.save
            && self.pending_delete.is_empty()
        {
            let document_target = self.state["preview"].as_i64().or_else(|| {
                (self.state["view"] == "details"
                    && matches!(self.state["tab"].as_str(), Some("text" | "pages")))
                .then(|| self.state["cursor"].as_i64())
                .flatten()
            });
            let document_preview = document_target.is_some_and(|id| {
                self.events.iter().any(|event| {
                    event["id"] == id
                        && (event["kind"] == "text_fragment"
                            || event["name"].as_str().is_some_and(|name| {
                                katran::file_types::is_markdown(std::path::Path::new(name))
                            }))
                })
            });
            self.text_preview
                .handle_view_shortcuts(&ctx, document_preview);
            let table_preview = self.state["preview"].as_i64().is_some_and(|id| {
                self.events
                    .iter()
                    .any(|event| event["id"] == id && event["kind"] == "table_fragment")
            });
            self.table_preview
                .handle_view_shortcuts(&ctx, table_preview);
            let keys = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| {
                        if let egui::Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } = e
                        {
                            Some((*key, *modifiers))
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
            });
            for (key, modifiers) in keys {
                // Pinned reordering is a single shortcut action. Key-repeat must
                // not fall through to Ctrl+arrow selection/navigation.
                if modifiers.ctrl && modifiers.alt {
                    continue;
                }
                if self.state["view"] == "details" && ctx.egui_wants_keyboard_input() {
                    continue;
                }
                if ctx.egui_wants_keyboard_input()
                    && matches!(key, egui::Key::ArrowLeft | egui::Key::ArrowRight)
                {
                    continue;
                }
                let preview = self.state["preview"].is_i64();
                let mut delta = match key {
                    egui::Key::ArrowDown | egui::Key::ArrowRight if preview => Some(1),
                    egui::Key::ArrowUp | egui::Key::ArrowLeft if preview => Some(-1),
                    egui::Key::ArrowDown => Some(columns as i32),
                    egui::Key::ArrowUp => Some(-(columns as i32)),
                    egui::Key::ArrowLeft if gallery => Some(-1),
                    egui::Key::ArrowRight if gallery => Some(1),
                    _ => None,
                };
                if !preview
                    && self.state["emoji_catalogue"] == true
                    && matches!(key, egui::Key::ArrowUp | egui::Key::ArrowDown)
                {
                    delta = self.state["cursor"]
                        .as_i64()
                        .and_then(|id| visible.iter().position(|e| e["id"] == id))
                        .and_then(|index| {
                            category_divider::vertical_target(
                                &visible,
                                columns,
                                index,
                                key == egui::Key::ArrowDown,
                            )
                            .map(|target| target as i32 - index as i32)
                        });
                }
                if let Some(delta) = delta {
                    if let Some(id) = ctx.memory(|m| m.focused()) {
                        ctx.memory_mut(|m| m.surrender_focus(id));
                    }
                    ctx.input_mut(|i| i.consume_key(modifiers, key));
                    self.state = self.call(if preview {
                        Command::NavigatePreview { delta }
                    } else {
                        Command::Navigate {
                            delta,
                            mode: mode(modifiers),
                        }
                    });
                    self.scroll = true;
                }
            }
        }
        self.images.set_context(&self.state);
        self.text_preview.set_context(&self.state);
        self.table_preview.set_context(&self.state);
        self.shelf_view(root, &ctx, &visible, gallery, columns);
        self.emoji_categories_panel(&ctx);
        if self.pods_ui.selector_open {
            let mut chosen = None;
            let modal =
                egui::Modal::new(egui::Id::new("pods-collection-selector")).show(&ctx, |ui| {
                    ui.heading(i18n::tr("Коллекция Pods", "Pods collection"));
                    if ui.button(i18n::tr("Мои Pods", "My Pods")).clicked() {
                        chosen = Some(false);
                    }
                    if ui
                        .button(i18n::tr("Все emoji · Unicode 16", "All emoji · Unicode 16"))
                        .clicked()
                    {
                        chosen = Some(true);
                    }
                });
            if let Some(enabled) = chosen {
                self.pods_ui.selector_open = false;
                self.state = self.call(Command::SetEmojiCatalogue { enabled });
                self.query.clear();
                self.loaded_query.clear();
                self.events.clear();
                self.refresh();
            } else if modal.should_close() {
                self.pods_ui.selector_open = false;
            }
        }
        self.sort_notice(&ctx);
        if self.api.is_some() {
            self.info_panel(&ctx);
            self.workspace_panel(&ctx);
            self.pinned_panel(&ctx);
            self.sort_menu(&ctx);
            self.palette(&ctx);
            self.reader_controls(&ctx);
            self.tag_menu_panel(&ctx);
            self.open_apps_panel(&ctx);
        }
        if let Some(api) = self.api.as_mut()
            && self.settings_ui.show(&ctx, api)
        {
            self.state = self.call(Command::Interaction);
            self.refresh();
            ctx.request_repaint();
        }
        if self.settings_ui.take_link_refresh_requested() {
            let mut ids = Vec::new();
            let mut after_id = 0;
            loop {
                let page = self.call(Command::ListLinkIds {
                    after_id,
                    limit: 500,
                });
                if !page["ids"].is_array() {
                    self.message = i18n::tr(
                        "Не удалось получить список сохранённых ссылок",
                        "Could not list saved links",
                    )
                    .into();
                    ids.clear();
                    break;
                }
                ids.extend(
                    page["ids"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter_map(Value::as_i64),
                );
                let Some(next) = page["next_after_id"].as_i64() else {
                    break;
                };
                if next <= after_id {
                    self.message = i18n::tr(
                        "Не удалось продолжить список ссылок",
                        "Could not continue listing links",
                    )
                    .into();
                    ids.clear();
                    break;
                }
                after_id = next;
            }
            if !ids.is_empty() {
                self.link_cards.refresh_all(ids, &ctx);
            } else if self.message.is_empty() {
                self.message = i18n::tr("Сохранённых ссылок пока нет", "No saved links yet").into();
            }
        }
        let progress = self.link_cards.progress(&ctx);
        if progress != self.link_refresh_last {
            self.link_refresh_last = progress;
            if let Some((done, total, unavailable)) = progress {
                self.message = if done < total {
                    if i18n::is_english() {
                        format!("Link icons: {done}/{total}")
                    } else {
                        format!("Значки ссылок: {done}/{total}")
                    }
                } else {
                    if i18n::is_english() {
                        format!(
                            "Link icons updated: {done}/{total}, without favicon: {unavailable}"
                        )
                    } else {
                        format!(
                            "Значки ссылок обновлены: {done}/{total}, без favicon: {unavailable}"
                        )
                    }
                };
            }
        }
        if self.api.is_some()
            && self.job.is_none()
            && self.capture_job.is_none()
            && !self.overlay_ui.pending
            && !self.settings_ui.background_busy()
            && (self.restart_pending || self.settings_ui.take_restart_requested())
        {
            self.restart_pending = false;
            let result = self.call(Command::RestartApplication);
            if result["restart_requested"] == true {
                match restart_ui::spawn_successor() {
                    Ok(()) => self.quit_application(&ctx),
                    Err(error) => self.message = error,
                }
            }
        }
        if self.job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        if self.api.is_some() && !self.pending_delete.is_empty() {
            let result=egui::Modal::new(egui::Id::new("delete-confirmation")).show(&ctx,|ui| {
                if self.state["tab"] == "desktop" {
                    ui.heading(i18n::tr("Удалить сохранённые фоны?", "Delete saved backgrounds?"));
                    ui.label(if i18n::is_english() { format!("Selected items: {}. Managed copies will be deleted.", self.pending_delete.len()) } else { format!("Выбрано объектов: {}. Сохранённые копии будут удалены.", self.pending_delete.len()) });
                } else if self.pending_delete_originals {
                    ui.heading(if self.pending_delete_recycle && !self.pending_delete_permanent { i18n::tr("Переместить файлы в корзину?", "Move files to Recycle Bin?") } else { i18n::tr("Удалить оригиналы с диска?", "Delete originals from disk?") });
                    ui.label(if i18n::is_english() { format!("Selected items: {}.", self.pending_delete.len()) } else { format!("Выбрано объектов: {}.", self.pending_delete.len()) });
                    if self.pending_delete_permanent { ui.label(i18n::tr("Оригиналы снимков ShareX будут удалены безвозвратно, без корзины.", "Original ShareX screenshots will be deleted permanently, without the Recycle Bin.")); }
                    if self.pending_delete_recycle { ui.label(i18n::tr("Выбранные оригиналы будут перемещены в корзину Windows.", "Selected originals will be moved to the Windows Recycle Bin.")); }
                    ui.label(i18n::tr("Остальные выбранные объекты будут убраны с полки.", "Other selected items will be removed from the shelf."));
                } else {
                    ui.heading(if i18n::is_english() { format!("Remove {} items from shelf?",self.pending_delete.len()) } else { format!("Убрать с полки {} объектов?",self.pending_delete.len()) });
                    ui.label(i18n::tr("Исходные файлы останутся на месте. Временные копии без других ссылок будут удалены.", "Source files stay in place. Temporary copies with no other references will be deleted."));
                }
                let enter=ctx.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Enter));
                let label = if self.state["tab"] == "desktop" { i18n::tr("Удалить · Enter", "Delete · Enter") } else if self.pending_delete_recycle && !self.pending_delete_permanent { i18n::tr("В корзину · Enter", "Recycle · Enter") } else if self.pending_delete_originals { i18n::tr("Удалить оригиналы · Enter", "Delete originals · Enter") } else { i18n::tr("Убрать · Enter", "Remove · Enter") };
                if ui.button(label).clicked()||enter {
                    let ids=self.pending_delete.clone();
                    if self.start_job(Command::DeleteSelection{ids,confirmed:true},false,ctx.clone()) {self.pending_delete.clear();}
                }
                if ui.button(i18n::tr("Отмена · Esc", "Cancel · Esc")).clicked(){self.pending_delete.clear();}
            });
            if result.should_close() {
                self.pending_delete.clear();
            }
        }
        #[cfg(not(feature = "clipboard-events"))]
        if self.capture {
            ctx.request_repaint_after(CLIPBOARD_POLL_INTERVAL);
        }
        if self.api.is_some() && self.save {
            let result = egui::Modal::new(egui::Id::new("destination")).show(&ctx, |ui| {
                ui.heading(i18n::tr("Сохранить копии", "Save copies"));
                ui.label(i18n::tr(
                    "Существующая папка назначения",
                    "Existing destination folder",
                ));
                let r = ui.add(ui_foundation::text_field(
                    egui::TextEdit::singleline(&mut self.destination).desired_width(420.0),
                ));
                r.request_focus();
                if ui
                    .button(i18n::tr("Сохранить · Enter", "Save · Enter"))
                    .clicked()
                    || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
                {
                    let ids = self.call(Command::RunAction { id: "save".into() })["ids"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_i64)
                        .collect();
                    let destination = PathBuf::from(&self.destination);
                    if self.start_job(Command::Import { ids, destination }, false, ctx.clone()) {
                        self.save = false;
                        self.message = i18n::tr("Сохранение копий…", "Saving copies…").into();
                    }
                }
            });
            if result.should_close() {
                self.save = false;
            }
        }
        #[cfg(not(feature = "clipboard-events"))]
        if self.capture
            && self.api.is_some()
            && self.native_drag.is_none()
            && !self.actions
            && !self.sorting_input.is_open()
            && !self.open_apps.open
            && !self.workspace.open
            && !self.info.is_open()
            && !self.pinned_ui.open
            && !self.tag_menu.open
            && !self.save
            && self.shortcut_editor.is_none()
            && self.pending_delete.is_empty()
        {
            if self.last_poll.elapsed() >= CLIPBOARD_POLL_INTERVAL {
                self.last_poll = Instant::now();
                self.start_job(Command::PollClipboard, true, ctx.clone());
            }
            ctx.request_repaint_after(poll_delay(self.last_poll.elapsed()));
        }
        self.paint_transfer_busy(&ctx);
    }
}
impl eframe::App for Shelf {
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        self.overlay_ui.animation.cancel(self.native_window);
        if let Some(gl) = gl {
            optical_gpu::destroy(gl);
        }
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        if self.glass_active {
            [0.0, 0.0, 0.0, 0.0]
        } else if self.transparent_viewport {
            Color32::from_rgb(12, 12, 12).to_normalized_gamma_f32()
        } else {
            Color32::from_rgba_unmultiplied(12, 12, 12, 180).to_normalized_gamma_f32()
        }
    }
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.tag_menu_lifecycle(ctx);
        self.tray_tick(ctx);
        self.overlay_tick(ctx);
        self.video_background_tick(ctx);
        self.media_preview_lifecycle(ctx);
        if self
            .overlay_ui
            .animation
            .tick(self.native_window, self.video_background.frame_serial())
        {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if self.overlay_ui.animation.take_hidden() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        self.finish_job();
        self.poll_link_metadata_jobs(ctx);
        self.finish_folder_page(ctx);
        self.preview_warmup_tick(ctx);
        if self.api.is_some() {
            self.open_apps_tick(ctx);
        }
        if self.job.is_some()
            || self.folder_page_job.is_some()
            || self.capture_job.is_some()
            || self.preview_warmup.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if let Some(rx) = &self.activation_rx {
            self.activation_pending |= rx.try_iter().next().is_some();
        }
        if self.activation_pending {
            if self.api.is_some() {
                self.close_shelf_search(ctx);
                self.consume_launch_folders();
                let reply = self.call(Command::ActivateWindow);
                if reply["activation_requested"] == true {
                    self.call(Command::SetWindowVisibility { visible: true });
                    let foreground = single_instance::show(self.native_window);
                    if let Some(log) = &self.logger {
                        log.record(
                            "window_activation",
                            serde_json::json!({"serial":reply["serial"],"foreground":foreground}),
                        );
                    }
                }
                self.activation_pending = false;
            } else {
                ctx.request_repaint_after(Duration::from_millis(40));
            }
        }
        #[cfg(feature = "clipboard-events")]
        self.event_capture_tick(ctx);
        self.source_tick(ctx);
    }
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        self.cancel_released_notion_drag(ctx, input);
        if self.transfer_input_reserved() {
            let copy_bound = self.shortcuts.iter().any(|shortcut| {
                shortcut.id == "transfer_copy"
                    && shortcut.binding.as_deref().is_some_and(|binding| {
                        binding.split(" / ").any(|binding| binding == "Ctrl Tab")
                    })
            });
            let repeated_copy = copy_bound && input.focused && input.events.iter().any(|event| matches!(event,
                egui::Event::Key { key: egui::Key::Tab, pressed: true, repeat: false, modifiers, .. }
                    if *modifiers == egui::Modifiers::CTRL));
            input.events.retain(|event| {
                matches!(
                    event,
                    egui::Event::Key { pressed: false, .. }
                        | egui::Event::PointerButton { pressed: false, .. }
                        | egui::Event::PointerMoved(_)
                        | egui::Event::PointerGone
                        | egui::Event::WindowFocused(_)
                )
            });
            if repeated_copy {
                self.queue_transfer_copy();
            }
        }
        // Eframe invokes this before Context::run_ui, outside egui locks.
        self.finish_job();
        if input.focused
            && self.api.is_some()
            && !self.modal_owns_input()
            && ctx.memory(|memory| memory.has_focus(egui::Id::new("shelf-search")))
        {
            let mut escape = false;
            input.events.retain(|event| {
                let matched = matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                        ..
                    }
                );
                escape |= matched;
                !matched
            });
            if escape {
                self.close_shelf_search(ctx);
            }
        }
        self.perform_native_drag(ctx, input);
        let starts_sort=!self.modal_owns_input() && !ctx.egui_wants_keyboard_input() && input.events.iter().any(|e|matches!(e,
            egui::Event::Key{key,physical_key,pressed:true,modifiers,..}
                if physical_key.unwrap_or(*key)==egui::Key::Comma && !modifiers.ctrl && !modifiers.alt && !modifiers.command));
        let starts_tag = !self.modal_owns_input()
            && self.state["preview"].is_null()
            && !ctx.egui_wants_keyboard_input()
            && !search_or_text_edit_focused(ctx)
            && input.events.iter().any(|e| matches!(e, egui::Event::Key { key, physical_key, pressed: true, modifiers, .. } if modifiers.is_none() && physical_key.unwrap_or(*key) == egui::Key::Slash));
        let modal = self.modal_owns_input() || starts_sort || starts_tag;
        let copying_bound = self.shortcuts.iter().any(|s| {
            s.id == "transfer_copy"
                && s.binding
                    .as_deref()
                    .is_some_and(|b| b.split(" / ").any(|b| b == "Ctrl Tab"))
        });
        let editing = ctx
            .memory(|m| m.focused())
            .is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
        if copying_bound && input.focused && !modal && !editing {
            let mut copy = false;
            input.events.retain(|e| match e {
                egui::Event::Key {
                    key: egui::Key::Tab,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } if *modifiers == egui::Modifiers::CTRL => {
                    copy |= !*repeat;
                    false
                }
                _ => true,
            });
            if copy {
                self.pending_tab_action = Some("transfer_copy".into());
            }
        }
        if self.navigation_input.intercept(ctx, input, modal) {
            self.pending_tab_action = Some("tab_toggle".into());
        }
    }
    fn ui(&mut self, root: &mut egui::Ui, _: &mut eframe::Frame) {
        self.render(root);
    }
}
fn main() -> eframe::Result {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--glass-lab")) {
        return glass_lab::run();
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--glass-lab-render")) {
        return glass_lab::export()
            .map_err(|e| eframe::Error::AppCreation(Box::new(std::io::Error::other(e))));
    }

    restart_ui::wait_for_predecessor()
        .map_err(|error| eframe::Error::AppCreation(Box::new(std::io::Error::other(error))))?;
    if let Some(code) = katran::shell_visual_worker::run_if_requested() {
        std::process::exit(code);
    }
    app_identity::initialize();
    let optical_demo =
        std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--optical-demo"));
    let launch =
        if optical_demo {
            launch_args::Arguments::default()
        } else {
            launch_args::parse(restart_ui::startup_args().map_err(|error| {
                eframe::Error::AppCreation(Box::new(std::io::Error::other(error)))
            })?)
            .map_err(|error| eframe::Error::AppCreation(Box::new(error)))?
        };
    let root = if optical_demo {
        PathBuf::from("runtime/optical-demo-data")
    } else {
        launch
            .profile
            .unwrap_or_else(|| PathBuf::from("katran-data"))
    };
    let new_optical_demo = optical_demo && !root.join("settings.json").exists();
    if let Some(folder) = &launch.folder {
        std::fs::create_dir_all(&root)
            .map_err(|error| eframe::Error::AppCreation(Box::new(error)))?;
        katran::folder_launch::enqueue(&root, folder)
            .map_err(|error| eframe::Error::AppCreation(Box::new(error)))?;
    }
    let Some(instance) = single_instance::acquire(&root)
        .map_err(|error| eframe::Error::AppCreation(Box::new(error)))?
    else {
        return Ok(());
    };
    let mut api = Service::open(&root, DEFAULT_QUOTA).unwrap_or_else(|e| {
        eprintln!("{}", e.message);
        std::process::exit(1)
    });
    // Observe the external application before eframe creates/activates Katran.
    // Synthetic API/headless tests never install native foreground hooks.
    #[cfg(all(windows, not(test)))]
    match katran::overlay_windows::WindowsHost::with_observer() {
        Ok(host) => api.set_overlay_host(Box::new(host)),
        Err(error) => eprintln!("Foreground tracking: {}", error.code),
    }
    let initial_settings = api.execute(Request {
        api_version: 1,
        request_id: "startup-language".into(),
        command: Command::GetSettings,
    });
    i18n::set(if initial_settings["result"]["language"] == "en" {
        katran::settings::Language::English
    } else {
        katran::settings::Language::Russian
    });
    if optical_demo {
        let mut execute = |command| {
            api.execute(Request {
                api_version: 1,
                request_id: "optical-demo".into(),
                command,
            })
        };
        if new_optical_demo {
            let mut settings = katran::settings::Settings::defaults(DEFAULT_QUOTA);
            settings.capture_on_start = false;
            settings.downloads_enabled = false;
            settings.theme = katran::theme::ThemePreferences {
                preset: katran::theme::Preset::BlueExperimental,
                lily_background: Some(1),
                optical_strength: 65,
                ..Default::default()
            };
            execute(Command::SetSettings { settings });
            for i in 0..6u8 {
                let mut image = image::RgbaImage::new(64, 64);
                for (x, y, pixel) in image.enumerate_pixels_mut() {
                    if (x as i32 - 32).pow(2) + (y as i32 - 32).pow(2) < 225 {
                        *pixel = image::Rgba([50 + i * 30, 180, 230, 230]);
                    }
                }
                let mut bytes = std::io::Cursor::new(Vec::new());
                image::DynamicImage::ImageRgba8(image)
                    .write_to(&mut bytes, image::ImageFormat::Png)
                    .expect("synthetic demo PNG");
                execute(Command::IngestBytes {
                    name: format!("Avilon-{}.png", i + 1),
                    bytes: bytes.into_inner(),
                    source: "optical-demo".into(),
                });
            }
        }
        execute(Command::SetCaptureEnabled { enabled: false });
    }
    let warmup = api.execute(Request {
        api_version: 1,
        request_id: "startup-preview".into(),
        command: Command::BeginJob {
            command: Box::new(Command::EnsurePreviewBackend),
        },
    });
    let preview_warmup = warmup["result"]["job_id"]
        .as_u64()
        .map(katran::domain_jobs::JobId);
    let logger = katran::diagnostics::Logger::start(&root).ok();
    if let Some(logger) = &logger {
        api.attach_logger(logger.clone());
    }
    let mut app = Shelf {
        #[cfg(feature = "clipboard-events")]
        clipboard_events: Default::default(),
        instance: Some(instance),
        activation_rx: None,
        activation_pending: true,
        launch_root: Some(root.clone()),
        restart_pending: false,
        native_drag: None,
        shelf_click: None,
        shelf_double_click_delay: shelf_view::double_click_delay(),
        navigation_input: navigation_input::State::default(),
        shelf_search_input: shelf_search_input::State::default(),
        selection_reset_serial: 0,
        overlay_ui: overlay_ui::State::default(),
        pods_ui: pods_ui::State::default(),
        emoji_ai: emoji_ai_ui::State::default(),
        media_preview: Default::default(),
        video_background: Default::default(),
        video_background_id: None,
        video_background_source: None,
        video_visible: true,
        video_play_hidden: false,
        native_window: 0,
        logger,
        pending_delete: Vec::new(),
        pending_delete_originals: false,
        pending_delete_permanent: false,
        pending_delete_recycle: false,
        settings_ui: settings_ui::State::default(),
        wallpaper_job: false,
        wallpaper_notice: None,
        open_apps: open_apps_ui::State::default(),
        workspace: workspace_ui::State::default(),
        info: info_bar::State::default(),
        pinned_ui: pinned_ui::State::default(),
        tag_menu: tag_menu_ui::State::default(),
        tag_material_cache: tag_material_ui::Cache::default(),
        shortcut_editor: None,
        api: Some(api),
        job: None,
        transfer_busy: None,
        #[cfg(test)]
        transfer_begin_count: 0,
        folder_page_job: None,
        pending_folder_select_all: false,
        capture_job: None,
        link_metadata_jobs: std::collections::VecDeque::new(),
        link_metadata_next_poll: None,
        audio_extract: audio_extract_ui::State::default(),
        upscale: upscale_ui::State::default(),
        preview_warmup,
        pending_preview: None,
        pending_drops: Vec::new(),
        files_picker: None,
        pending_file_pick: None,
        pending_copy: None,
        pending_copy_ids: None,
        pending_transfer_copies: std::collections::VecDeque::new(),
        sources: source_jobs::Sources::default(),
        busy_text_editing: false,
        pending_tab_action: None,
        tab_order: katran::tab_layout::default_order(),
        shortcuts: Vec::new(),
        gallery_columns: 4,
        pods_columns: 9,
        links_columns: 9,
        stream_rows: 3,
        pending_density: Vec::new(),
        images: Images::new(root.clone()),
        gallery_entrance: images::GalleryEntrance::default(),
        text_preview: text_preview_ui::TextPreview::new(root.clone()),
        text_draft_preview_dirty: false,
        details_metadata: details_metadata_ui::DetailsMetadata::new(root.clone()),
        link_cards: link_card_ui::State::new(root.clone()),
        link_refresh_last: None,
        table_preview: table_preview_ui::TablePreview::new(root),
        events: vec![],
        next_cursor: None,
        preloaded_has_more: false,
        tab_preload: Default::default(),
        startup_visuals: Default::default(),
        sorting_input: Default::default(),
        pending_sort: None,
        glass_active: false,
        transparent_viewport: false,
        sort_notice: None,
        favorite_notice: None,
        state: Value::Null,
        query: String::new(),
        loaded_query: String::new(),
        search_keyboard_only: false,
        experimental_glass_tabs: false,
        actions: false,
        action_query: String::new(),
        action_selected: 0,
        focus_actions: false,
        scroll_actions: false,
        save: false,
        destination: String::new(),
        message: String::new(),
        capture: false,
        #[cfg(any(not(feature = "clipboard-events"), test))]
        last_poll: Instant::now(),
        scroll: false,
    };
    app.state = app.call(Command::Interaction);
    app.refresh();
    let settings = app.call(Command::GetSettings);
    let theme: katran::theme::ThemePreferences =
        serde_json::from_value(settings["theme"].clone()).unwrap_or_default();
    let window_resizable = settings["window_resizable"] == true;
    let ui_font = serde_json::from_value(settings["ui_font"].clone()).unwrap_or_default();
    app.video_play_hidden = theme.video_play_hidden;
    let glass_start = theme.preset == katran::theme::Preset::BlueExperimental && theme.glass;
    app.transparent_viewport = glass_start;
    app.configure_pods_font(&settings);
    let startup_settings = serde_json::from_value(settings).unwrap_or_default();
    app.prepare_startup_visuals(&startup_settings);
    eframe::run_native(
        "Katran",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_icon(app_identity::window_icon())
                .with_inner_size([940.0, 680.0])
                .with_min_inner_size([640.0, 440.0])
                .with_resizable(window_resizable)
                .with_decorations(false)
                .with_transparent(glass_start),
            ..Default::default()
        },
        Box::new(move |cc| {
            cc.egui_ctx
                .data_mut(|d| d.insert_temp(egui::Id::new("optical-gpu-ready"), cc.gl.is_some()));
            cc.egui_ctx
                .options_mut(|options| options.zoom_with_keyboard = false);
            #[cfg(feature = "clipboard-events")]
            {
                app.clipboard_events =
                    clipboard_events_ui::State::start(&cc.egui_ctx, app.logger.clone());
            }
            #[cfg(windows)]
            {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                if let Ok(handle) = cc.window_handle()
                    && let RawWindowHandle::Win32(window) = handle.as_raw()
                {
                    app.native_window = window.hwnd.get() as u64;
                    if glass_start {
                        match window_material::apply(app.native_window as isize, true) {
                            Ok(()) => {
                                app.glass_active = true;
                                cc.egui_ctx.data_mut(|d| {
                                    d.insert_temp(egui::Id::new("native-glass-active"), true)
                                });
                            }
                            Err(error) => app.message = error,
                        }
                    }
                    if let Some(instance) = app.instance.as_mut() {
                        instance.bind(app.native_window)?;
                        let (tx, rx) = mpsc::channel();
                        app.activation_rx = Some(rx);
                        let ctx = cc.egui_ctx.clone();
                        instance.listen(move || {
                            let _ = tx.send(());
                            ctx.request_repaint();
                        });
                    }
                }
            }
            ui_style::install(&cc.egui_ctx);
            ui_fonts::apply(&cc.egui_ctx, ui_font);
            egui_extras::install_image_loaders(&cc.egui_ctx);
            app.startup_visuals
                .upload(&cc.egui_ctx, &mut app.images, &mut app.pods_ui);
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn video_arrow_chords_seek_and_hold_without_consuming_ordinary_navigation() {
        let ctx = egui::Context::default();
        let key = |key, modifiers, repeat| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat,
            modifiers,
        };
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![
                    key(egui::Key::ArrowRight, egui::Modifiers::CTRL, false),
                    key(egui::Key::ArrowLeft, egui::Modifiers::SHIFT, true),
                    key(egui::Key::ArrowRight, egui::Modifiers::ALT, true),
                    key(egui::Key::ArrowLeft, egui::Modifiers::NONE, false),
                ],
                ..Default::default()
            },
            |_| {
                ctx.input_mut(|input| input.modifiers = egui::Modifiers::ALT);
                assert_eq!(take_video_seek_keys(&ctx), Some(-9000));
                ctx.input(|input| {
                    assert_eq!(
                        input
                            .events
                            .iter()
                            .filter(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
                            .count(),
                        1
                    );
                });
                // Both arrows held: no ambiguous frame direction.
                assert_eq!(video_frame_hold_direction(&ctx), None);
            },
        );
        output.textures_delta.clear();
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::ArrowLeft,
                    physical_key: Some(egui::Key::ArrowLeft),
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::ALT,
                }],
                ..Default::default()
            },
            |_| {
                ctx.input_mut(|input| input.modifiers = egui::Modifiers::ALT);
                assert_eq!(video_frame_hold_direction(&ctx), Some(false));
            },
        );
        output.textures_delta.clear();
        let mut output = ctx.run_ui(
            egui::RawInput {
                focused: false,
                ..Default::default()
            },
            |_| {
                assert_eq!(video_frame_hold_direction(&ctx), None);
            },
        );
        output.textures_delta.clear();
    }
    #[test]
    fn video_p_does_not_capture_search_or_modal_input() {
        let profile = tempfile::tempdir().unwrap();
        let mut app = test_shelf(profile.path());
        app.shortcuts = serde_json::from_value(app.call(Command::Shortcuts)).unwrap();
        app.video_visible = true;
        app.state = serde_json::json!({"preview":1,"view":"gallery","tab":"folder"});
        app.events = vec![
            serde_json::json!({"id":1,"revision":"r","kind":"file_reference","path":"C:/synthetic.mp4","name":"synthetic.mp4"}),
        ];
        let ctx = egui::Context::default();
        for (search, modal) in [(true, false), (false, true), (false, false)] {
            let search_id = egui::Id::new("shelf-search");
            ctx.memory_mut(|memory| {
                if search {
                    memory.request_focus(search_id)
                } else {
                    memory.surrender_focus(search_id)
                }
            });
            app.actions = modal;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![
                        egui::Event::Key {
                            key: egui::Key::P,
                            physical_key: Some(egui::Key::P),
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        },
                        egui::Event::Text("p".into()),
                    ],
                    ..Default::default()
                },
                |_| {
                    app.media_pause_input(&ctx);
                    let retained = ctx.input(|input| {
                        input
                            .events
                            .iter()
                            .any(|event| matches!(event,egui::Event::Text(text) if text=="p"))
                    });
                    assert_eq!(retained, search || modal);
                },
            );
            output.textures_delta.clear();
            let mut release = ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: egui::Key::P,
                        physical_key: Some(egui::Key::P),
                        pressed: false,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |_| {},
            );
            release.textures_delta.clear();
        }
    }
    #[test]
    fn video_shortcut_respects_rebinding() {
        let profile = tempfile::tempdir().unwrap();
        let mut app = test_shelf(profile.path());
        app.call(Command::SetShortcut {
            id: "video_pause".into(),
            binding: Some("Q".into()),
            replace: false,
            reset: false,
        });
        app.shortcuts = serde_json::from_value(app.call(Command::Shortcuts)).unwrap();
        app.video_visible = true;
        app.state = serde_json::json!({"preview":1,"view":"gallery","tab":"folder"});
        app.events = vec![
            serde_json::json!({"id":1,"revision":"r","kind":"file_reference","path":"C:/synthetic.mp4","name":"synthetic.mp4"}),
        ];
        let ctx = egui::Context::default();
        for (key, captured) in [(egui::Key::P, false), (egui::Key::Q, true)] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![
                        egui::Event::Key {
                            key,
                            physical_key: Some(key),
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        },
                        egui::Event::Text(key.name().to_lowercase()),
                    ],
                    ..Default::default()
                },
                |_| {
                    app.media_pause_input(&ctx);
                    assert_eq!(
                        ctx.input(|input| input
                            .events
                            .iter()
                            .any(|event| matches!(event, egui::Event::Text(_)))),
                        !captured
                    );
                },
            );
            output.textures_delta.clear();
        }
    }

    pub(super) fn drain_folder(app: &mut Shelf) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.folder_page_job.is_some() {
            app.finish_folder_page(&egui::Context::default());
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    pub(super) fn test_shelf(root: &std::path::Path) -> Shelf {
        struct NoExternalPreview;
        impl katran::quicklook::Launcher for NoExternalPreview {
            fn launch(&self, _: &std::path::Path) -> katran::api::Result<()> {
                Err(katran::api::ApiError {
                    code: "test_preview_disabled".into(),
                    message: "External preview disabled in tests".into(),
                })
            }
        }
        struct NoExternalFile;
        impl katran::open_file::Launcher for NoExternalFile {
            fn launch(
                &self,
                _: &std::path::Path,
                _: katran::open_file::Operation,
            ) -> katran::api::Result<()> {
                Err(katran::api::ApiError {
                    code: "test_file_disabled".into(),
                    message: "External file disabled in tests".into(),
                })
            }
        }
        struct FakeApps;
        impl katran::app_handlers::Provider for FakeApps {
            fn discover(&self, _: &str) -> katran::Result<Vec<katran::app_handlers::AppHandler>> {
                Ok(vec![])
            }
            fn invoke(&self, _: &str, _: &str, _: &std::path::Path) -> katran::Result<()> {
                Ok(())
            }
        }
        let mut api = Service::open(root, 10000).unwrap();
        let mut settings: katran::settings::Settings = serde_json::from_value(
            api.execute(Request {
                api_version: 1,
                request_id: "test-settings".into(),
                command: Command::GetSettings,
            })["result"]
                .clone(),
        )
        .unwrap();
        settings.language = katran::settings::Language::Russian;
        api.execute(Request {
            api_version: 1,
            request_id: "test-language".into(),
            command: Command::SetSettings { settings },
        });
        i18n::set(katran::settings::Language::Russian);
        api.set_app_provider(Box::new(FakeApps));
        api.set_file_launcher(Box::new(NoExternalFile));
        api.set_preview_launcher(Box::new(NoExternalPreview));
        api.execute(Request {
            api_version: 1,
            request_id: "test-all".into(),
            command: Command::SetTab {
                tab: katran::interaction::ShelfTab::All,
            },
        });
        let mut settings: katran::settings::Settings = serde_json::from_value(
            api.execute(Request {
                api_version: 1,
                request_id: "test-no-personal-folders".into(),
                command: Command::GetSettings,
            })["result"]
                .clone(),
        )
        .unwrap();
        settings.downloads_folder = Some(root.join("synthetic-downloads"));
        // These behavioral fixtures exercise the stable baseline; theme-specific tests opt in.
        settings.theme = katran::theme::ThemePreferences::default();
        api.execute(Request {
            api_version: 1,
            request_id: "test-no-personal-folders".into(),
            command: Command::SetSettings { settings },
        });
        Shelf {
            #[cfg(feature = "clipboard-events")]
            clipboard_events: Default::default(),
            instance: None,
            activation_rx: None,
            activation_pending: false,
            launch_root: None,
            restart_pending: false,
            native_drag: None,
            shelf_click: None,
            shelf_double_click_delay: 0.5,
            navigation_input: navigation_input::State::default(),
            shelf_search_input: shelf_search_input::State::default(),
            selection_reset_serial: 0,
            overlay_ui: overlay_ui::State::default(),
            pods_ui: pods_ui::State::default(),
            emoji_ai: emoji_ai_ui::State::default(),
            media_preview: Default::default(),
            video_background: Default::default(),
            video_background_id: None,
            video_background_source: None,
            video_visible: true,
            video_play_hidden: false,
            native_window: 77,
            logger: None,
            pending_delete: Vec::new(),
            pending_delete_originals: false,
            pending_delete_permanent: false,
            pending_delete_recycle: false,
            settings_ui: settings_ui::State::default(),
            wallpaper_job: false,
            wallpaper_notice: None,
            open_apps: open_apps_ui::State::default(),
            workspace: workspace_ui::State::default(),
            info: info_bar::State::default(),
            pinned_ui: pinned_ui::State::default(),
            tag_menu: tag_menu_ui::State::default(),
            tag_material_cache: tag_material_ui::Cache::default(),
            shortcut_editor: None,
            api: Some(api),
            job: None,
            transfer_busy: None,
            #[cfg(test)]
            transfer_begin_count: 0,
            folder_page_job: None,
            pending_folder_select_all: false,
            capture_job: None,
            link_metadata_jobs: std::collections::VecDeque::new(),
            link_metadata_next_poll: None,
            audio_extract: audio_extract_ui::State::default(),
            upscale: upscale_ui::State::default(),
            preview_warmup: None,
            pending_preview: None,
            pending_drops: Vec::new(),
            files_picker: None,
            pending_file_pick: None,
            pending_copy: None,
            pending_copy_ids: None,
            pending_transfer_copies: std::collections::VecDeque::new(),
            sources: source_jobs::Sources::default(),
            busy_text_editing: false,
            pending_tab_action: None,
            tab_order: katran::tab_layout::default_order(),
            shortcuts: Vec::new(),
            gallery_columns: 4,
            pods_columns: 9,
            links_columns: 9,
            stream_rows: 3,
            pending_density: Vec::new(),
            images: Images::new(root.into()),
            gallery_entrance: images::GalleryEntrance::default(),
            text_preview: text_preview_ui::TextPreview::new(root.into()),
            text_draft_preview_dirty: false,
            details_metadata: details_metadata_ui::DetailsMetadata::new(root.into()),
            link_cards: link_card_ui::State::new(root.into()),
            link_refresh_last: None,
            table_preview: table_preview_ui::TablePreview::new(root.into()),
            events: vec![],
            next_cursor: None,
            preloaded_has_more: false,
            tab_preload: Default::default(),
            startup_visuals: Default::default(),
            sorting_input: Default::default(),
            pending_sort: None,
            glass_active: false,
            transparent_viewport: false,
            sort_notice: None,
            favorite_notice: None,
            state: Value::Null,
            query: String::new(),
            loaded_query: String::new(),
            search_keyboard_only: false,
            experimental_glass_tabs: false,
            actions: false,
            action_query: String::new(),
            action_selected: 0,
            focus_actions: false,
            scroll_actions: false,
            save: false,
            destination: String::new(),
            message: String::new(),
            capture: false,
            last_poll: Instant::now(),
            scroll: false,
        }
    }

    #[test]
    fn preview_updates_interaction_without_reloading_shelf() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let id = app.call(Command::IngestBytes {
            name: "synthetic.png".into(),
            bytes: vec![1, 2, 3],
            source: "test".into(),
        })["id"]
            .as_i64()
            .unwrap();
        app.call(Command::SetVisible { ids: vec![id] });
        app.state = app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        app.state = app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        app.call(Command::SetVisible { ids: vec![id] });
        app.state = app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        let logger = katran::diagnostics::Logger::start(root.path()).unwrap();
        app.api.as_mut().unwrap().attach_logger(logger.clone());
        let ctx = egui::Context::default();
        app.run("preview".into(), &ctx);
        assert_eq!(app.state["preview"], id);
        app.run("preview".into(), &ctx);
        assert!(app.state["preview"].is_null());
        app.run("quicklook".into(), &ctx);
        drain_domain_job(&mut app);
        assert_eq!(app.message, "External preview disabled in tests");
        app.run("refresh".into(), &ctx);
        assert!(logger.flush(std::time::Duration::from_secs(2)));
        let log = std::fs::read_to_string(root.path().join("logs/events.jsonl")).unwrap();
        let commands: Vec<String> = log
            .lines()
            .filter_map(|line| {
                let event: Value = serde_json::from_str(line).unwrap();
                (event["kind"] == "command").then(|| {
                    event["data"]["command"]["type"]
                        .as_str()
                        .unwrap()
                        .to_owned()
                })
            })
            .collect();
        assert_eq!(
            commands
                .iter()
                .filter(|c| c.as_str() == "browse_shelf_sorted")
                .count(),
            1,
            "Preview must not reload catalogue; only explicit Refresh browses"
        );
        assert!(
            !commands
                .iter()
                .any(|c| matches!(c.as_str(), "interaction" | "status")),
            "hot successful reads should not flood diagnostics"
        );
    }
    #[test]
    fn startup_preview_clicks_coalesce_and_stale_selection_is_discarded() {
        struct Preview(std::sync::Arc<std::sync::atomic::AtomicUsize>);
        impl katran::quicklook::Launcher for Preview {
            fn launch(&self, _: &std::path::Path) -> katran::api::Result<()> {
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            }
        }
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        app.api
            .as_mut()
            .unwrap()
            .set_preview_launcher(Box::new(Preview(count.clone())));
        let id = app.call(Command::IngestBytes {
            name: "synthetic.png".into(),
            bytes: vec![1, 2, 3],
            source: "test".into(),
        })["id"]
            .as_i64()
            .unwrap();
        app.call(Command::SetVisible { ids: vec![id] });
        app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        let ctx = egui::Context::default();
        app.preview_warmup = Some(katran::domain_jobs::JobId(u64::MAX));
        for _ in 0..20 {
            app.run("quicklook".into(), &ctx);
        }
        assert!(app.pending_preview.is_some());
        assert!(app.job.is_none());
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 0);
        app.preview_warmup = None;
        app.preview_warmup_tick(&ctx);
        let until = Instant::now() + Duration::from_secs(3);
        while app.job.is_some() && Instant::now() < until {
            app.finish_job();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 1);
        app.preview_warmup = Some(katran::domain_jobs::JobId(u64::MAX));
        app.run("quicklook".into(), &ctx);
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Downloads,
        });
        app.preview_warmup = None;
        app.preview_warmup_tick(&ctx);
        assert!(app.job.is_none());
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn gallery_respects_preference_and_minimum_width() {
        assert_eq!(effective_gallery_columns(900.0, 4), 4);
        assert_eq!(effective_gallery_columns(900.0, 5), 5);
        assert!(effective_gallery_columns(200.0, 12) < 12);
        assert_eq!(effective_gallery_columns(0.0, 12), 1);
    }

    #[test]
    fn density_shortcuts_keep_interface_scale_and_update_settings() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let ctx = egui::Context::default();
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        let scale = ctx.pixels_per_point();
        frame(&mut app, &ctx, egui::Key::Minus, egui::Modifiers::CTRL);
        assert_eq!(ctx.pixels_per_point(), scale);
        assert_eq!(app.call(Command::GetSettings)["gallery_columns"], 5);
        frame(&mut app, &ctx, egui::Key::Plus, egui::Modifiers::CTRL);
        assert_eq!(ctx.pixels_per_point(), scale);
        assert_eq!(app.call(Command::GetSettings)["gallery_columns"], 4);
        let mut release = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Plus,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        release.textures_delta.clear();
        frame(
            &mut app,
            &ctx,
            egui::Key::Plus,
            egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
        );
        assert_eq!(ctx.pixels_per_point(), scale);
        assert_eq!(app.call(Command::GetSettings)["gallery_columns"], 3);
    }

    #[test]
    fn link_density_shortcut_changes_links_without_changing_pods() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Links,
            enabled: true,
        });
        app.state = app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Links,
        });
        app.state = app.call(Command::SetView {
            view: katran::interaction::View::Gallery,
        });
        let ctx = egui::Context::default();
        frame(&mut app, &ctx, egui::Key::Minus, egui::Modifiers::CTRL);
        let settings = app.call(Command::GetSettings);
        assert_eq!(settings["links_columns"], 10);
        assert_eq!(settings["pods_columns"], 9);
    }

    #[test]
    fn reveal_works_from_ctrl_enter_and_quicklook_from_palette() {
        for palette in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let mut app = test_shelf(root.path());
            app.call(Command::SetTab {
                tab: katran::interaction::ShelfTab::Images,
            });
            let event = app.call(Command::IngestBytes {
                name: "selected.png".into(),
                bytes: vec![1],
                source: "test".into(),
            });
            let id = event["id"].as_i64().unwrap();
            app.refresh();
            app.state = app.call(Command::SetVisible { ids: vec![id] });
            app.actions = palette;
            app.action_query = "Просмотреть через QuickLook".into();
            let ctx = egui::Context::default();
            ui_style::install(&ctx);
            frame(
                &mut app,
                &ctx,
                egui::Key::Enter,
                if palette {
                    egui::Modifiers::NONE
                } else {
                    egui::Modifiers::CTRL
                },
            );
            assert_eq!(
                app.message,
                if palette {
                    "External preview disabled in tests"
                } else {
                    "External file disabled in tests"
                }
            );
            assert!(app.call(Command::Interaction)["preview"].is_null());
        }
    }

    fn frame(app: &mut Shelf, ctx: &egui::Context, key: egui::Key, modifiers: egui::Modifiers) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(940.0, 680.0),
            )),
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        let mut output = ctx.run_ui(input, |ui| {
            // Exercise the real UI without any native window or system clipboard.
            app.render(ui);
        });
        output.textures_delta.clear();
        drain_domain_job(app);
    }

    #[test]
    fn escape_closes_overlays_and_preview_before_clearing_selection() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let first = app.call(Command::IngestBytes {
            name: "first.png".into(),
            bytes: vec![1],
            source: "test".into(),
        })["id"]
            .as_i64()
            .unwrap();
        let second = app.call(Command::IngestBytes {
            name: "second.png".into(),
            bytes: vec![2],
            source: "test".into(),
        })["id"]
            .as_i64()
            .unwrap();
        app.refresh();
        app.state = app.call(Command::SetVisible {
            ids: vec![first, second],
        });
        app.call(Command::Select {
            id: first,
            mode: SelectionMode::Replace,
        });
        app.state = app.call(Command::Select {
            id: second,
            mode: SelectionMode::Toggle,
        });
        app.state = app.call(Command::TogglePreview);
        app.actions = true;
        let selected = serde_json::json!([first, second]);
        let cursor = app.state["cursor"].clone();
        let ctx = egui::Context::default();
        ui_style::install(&ctx);

        frame(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
        assert!(!app.actions);
        assert_eq!(app.state["preview"], second);
        assert_eq!(app.state["selected"], selected);

        frame(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
        assert!(app.state["preview"].is_null());
        assert_eq!(app.state["selected"], selected);

        frame(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
        assert_eq!(app.state["selected"], serde_json::json!([]));
        assert_eq!(app.state["cursor"], cursor);
    }

    #[test]
    fn document_ctrl_arrows_keep_preview_and_selection() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Text,
            enabled: true,
        });
        for text in ["# Первый", "# Второй"] {
            app.call(Command::IngestText {
                text: text.into(),
                source: "test".into(),
            });
        }
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Text,
        });
        app.refresh();
        let id = app.events[0]["id"].as_i64().unwrap();
        app.call(Command::SetVisible {
            ids: app.events.iter().filter_map(|e| e["id"].as_i64()).collect(),
        });
        app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::Space, egui::Modifiers::NONE);
        let before = app.call(Command::Interaction);
        frame(&mut app, &ctx, egui::Key::ArrowRight, egui::Modifiers::CTRL);
        let right = app.call(Command::Interaction);
        assert_eq!(right["preview"], before["preview"]);
        assert_eq!(right["selected"], before["selected"]);
        frame(&mut app, &ctx, egui::Key::ArrowLeft, egui::Modifiers::CTRL);
        let left = app.call(Command::Interaction);
        assert_eq!(left["preview"], before["preview"]);
        assert_eq!(left["selected"], before["selected"]);
    }
    #[test]
    fn tables_space_opens_internal_grid_and_mode_keys_keep_current_item() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Tables,
            enabled: true,
        });
        for s in ["first", "second"] {
            app.call(Command::IngestTable {
                rows: vec![vec![s.into()]],
                source: "test".into(),
            });
        }
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Tables,
        });
        app.refresh();
        let ids: Vec<_> = app
            .events
            .iter()
            .filter_map(|event| event["id"].as_i64())
            .collect();
        let id = ids[0];
        app.call(Command::SetVisible { ids });
        app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::Space, egui::Modifiers::NONE);
        assert_eq!(app.call(Command::Interaction)["preview"], id);
        assert!(!app.message.contains("External preview"));
        frame(&mut app, &ctx, egui::Key::ArrowRight, egui::Modifiers::CTRL);
        assert_eq!(app.call(Command::Interaction)["preview"], id);
        frame(&mut app, &ctx, egui::Key::ArrowLeft, egui::Modifiers::CTRL);
        assert_eq!(app.call(Command::Interaction)["preview"], id);
        assert_eq!(
            app.call(Command::Interaction)["selected"],
            serde_json::json!([id])
        );
    }
    fn drain_domain_job(app: &mut Shelf) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while matches!(app.job, Some(UiJob::Domain { .. })) {
            app.finish_job();
            assert!(Instant::now() < deadline, "domain UI job did not complete");
            std::thread::yield_now();
        }
    }
    #[test]
    fn name_sort_replaces_selection_with_the_new_first_card() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.state = app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let mut ids = Vec::new();
        for (name, bytes) in [("alpha.png", vec![1]), ("zulu.png", vec![2])] {
            let event = app.call(Command::IngestBytes {
                name: name.into(),
                bytes,
                source: "test".into(),
            });
            ids.push(event["id"].as_i64().unwrap());
        }
        app.refresh();
        app.state = app.call(Command::SetVisible { ids: ids.clone() });
        app.state = app.call(Command::Select {
            id: ids[1],
            mode: SelectionMode::Replace,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        app.run("sort_name".into(), &ctx);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.render(ui));
        output.textures_delta.clear();
        assert_eq!(app.state["cursor"], ids[0]);
        assert_eq!(app.state["selected"], serde_json::json!([ids[0]]));
    }

    #[test]
    fn comma_sort_routes_domain_action_and_preserves_text_and_settings() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::Comma, egui::Modifiers::NONE);
        frame(&mut app, &ctx, egui::Key::O, egui::Modifiers::SHIFT);
        assert_eq!(app.call(Command::Interaction)["sort"]["mode"], "origin");
        assert_eq!(app.call(Command::Interaction)["sort"]["reverse"], true);
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("shelf-search")));
        frame(&mut app, &ctx, egui::Key::Comma, egui::Modifiers::NONE);
        frame(&mut app, &ctx, egui::Key::A, egui::Modifiers::NONE);
        assert_eq!(app.call(Command::Interaction)["sort"]["mode"], "origin");
        let mut released = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Comma,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        released.textures_delta.clear();
        frame(&mut app, &ctx, egui::Key::Comma, egui::Modifiers::CTRL);
        assert_eq!(app.call(Command::Interaction)["settings_open"], true);
    }
    #[test]
    fn sort_menu_takes_precedence_over_accidental_comma_binding() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        app.call(Command::SetView {
            view: katran::interaction::View::List,
        });
        app.call(Command::SetShortcut {
            id: "gallery".into(),
            binding: Some("Comma".into()),
            replace: false,
            reset: false,
        });
        frame(&mut app, &ctx, egui::Key::Comma, egui::Modifiers::NONE);
        assert_eq!(app.call(Command::Interaction)["view"], "list");
        assert!(app.sorting_input.is_open());
        frame(&mut app, &ctx, egui::Key::O, egui::Modifiers::NONE);
        assert_eq!(app.call(Command::Interaction)["sort"]["mode"], "origin");
        assert!(!app.sorting_input.is_open());
    }
    #[test]
    fn tabs_shortcuts_and_hidden_selection_use_domain_api() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let id = app.call(Command::IngestBytes {
            name: "hidden.png".into(),
            bytes: vec![1],
            source: "test".into(),
        })["id"]
            .as_i64()
            .unwrap();
        app.refresh();
        app.call(Command::SetVisible { ids: vec![id] });
        app.state = app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        // A worker may own the API when the selected item is temporarily unavailable.
        let api = app.api.take().unwrap();
        let (tx, rx) = mpsc::channel();
        app.job = Some(UiJob::UnavailableTransport(rx));
        app.events.clear();
        app.copy_request(&ctx);
        assert_eq!(app.pending_copy_ids, Some(vec![id]));
        tx.send((
            api,
            serde_json::json!({"ok":true,"result":{"captured":0}}),
            true,
        ))
        .unwrap();
        app.finish_job();
        assert!(
            matches!(app.take_queued_copy(), Some(Command::CopySmart { items }) if items.len()==1 && items[0].id==id)
        );
        frame(&mut app, &ctx, egui::Key::Num2, egui::Modifiers::NONE);
        assert_eq!(app.state["tab"], "screenshots");
        assert!(app.events.is_empty());
        assert!(app.state["selected"].as_array().unwrap().is_empty());
        assert!(app.state["cursor"].is_null());
        frame(&mut app, &ctx, egui::Key::Num3, egui::Modifiers::NONE);
        assert_eq!(app.state["tab"], "downloads");
        assert!(app.state["selected"].as_array().unwrap().is_empty());
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
        assert_eq!(app.state["tab"], "folder");
        app.call(Command::ShowSettings);
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
        assert_eq!(app.state["tab"], "downloads");
        app.call(Command::CloseSettings);
        app.actions = true;
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
        assert_eq!(app.state["tab"], "downloads");
    }
    #[test]
    fn copy_event_and_key_produce_one_shortcut_action() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let shortcuts: Vec<katran::shortcuts::ShortcutInfo> =
            serde_json::from_value(app.call(Command::Shortcuts)).unwrap();
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            events: vec![
                egui::Event::Copy,
                egui::Event::Key {
                    key: egui::Key::C,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::CTRL,
                },
            ],
            ..Default::default()
        };
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(input, |_ui| {
            actions.push(shortcuts_ui::take_action_with_editing(
                &ctx, &shortcuts, false,
            ));
            actions.push(shortcuts_ui::take_action_with_editing(
                &ctx, &shortcuts, false,
            ));
        });
        output.textures_delta.clear();
        assert_eq!(actions, vec![Some("copy".into()), None]);
    }
    #[test]
    fn search_motions_keep_typing_literal_and_recall_without_focus() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        for (index, name) in ["qw-first.png", "qw-second.png", "other.png"]
            .into_iter()
            .enumerate()
        {
            let event = app.call(Command::IngestBytes {
                name: name.into(),
                bytes: vec![index as u8],
                source: "test".into(),
            });
            assert!(event["id"].is_i64());
        }
        app.shortcuts = serde_json::from_value(app.call(Command::Shortcuts)).unwrap();
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        let search = egui::Id::new("shelf-search");
        let press = |app: &mut Shelf, events| {
            let mut input = egui::RawInput {
                events,
                ..Default::default()
            };
            eframe::App::raw_input_hook(app, &ctx, &mut input);
            let mut output = ctx.run_ui(input, |ui| app.render(ui));
            output.textures_delta.clear();
        };
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        };
        let pair = |letter, text: &str| {
            let release = |key| egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            vec![
                key(egui::Key::Q, egui::Modifiers::NONE),
                egui::Event::Text("q".into()),
                release(egui::Key::Q),
                key(letter, egui::Modifiers::NONE),
                egui::Event::Text(text.into()),
                release(letter),
            ]
        };
        press(&mut app, pair(egui::Key::Q, "q"));
        assert!(ctx.memory(|m| m.has_focus(search)));
        assert!(app.query.is_empty());
        press(&mut app, pair(egui::Key::W, "w"));
        assert_eq!(app.query, "qw");
        assert_eq!(app.events.len(), 2);
        let first = app.events[0]["id"].as_i64().unwrap();
        let second = app.events[1]["id"].as_i64().unwrap();
        app.call(Command::Select {
            id: second,
            mode: SelectionMode::Replace,
        });
        press(&mut app, vec![key(egui::Key::Enter, egui::Modifiers::NONE)]);
        assert!(!ctx.memory(|m| m.has_focus(search)));
        assert_eq!(app.query, "qw");
        assert_eq!(app.events.len(), 2);
        assert_eq!(app.state["cursor"], first);
        assert_eq!(app.state["selected"], serde_json::json!([first]));
        assert_eq!(
            app.call(Command::ShelfSearchHistory { query: None }),
            serde_json::json!(["qw"])
        );
        press(
            &mut app,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        assert!(app.query.is_empty());
        assert!(!ctx.memory(|m| m.has_focus(search)));
        app.call(Command::ShelfSearchHistory {
            query: Some("latest".into()),
        });
        press(&mut app, pair(egui::Key::W, "w"));
        assert_eq!(app.query, "latest");
        assert!(!ctx.memory(|m| m.has_focus(search)));
        press(&mut app, pair(egui::Key::W, "w"));
        assert_eq!(app.query, "qw");
        press(&mut app, pair(egui::Key::S, "s"));
        assert_eq!(app.query, "latest");
        press(&mut app, pair(egui::Key::Q, "q"));
        assert!(ctx.memory(|m| m.has_focus(search)));
        press(
            &mut app,
            vec![key(
                egui::Key::ArrowRight,
                egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
            )],
        );
        assert_ne!(app.state["tab"], "images");
        assert!(app.query.is_empty());
        assert!(!ctx.memory(|m| m.has_focus(search)));
        assert_eq!(
            app.call(Command::ShelfSearchHistory { query: None }),
            serde_json::json!([])
        );
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Pods,
        });
        app.call(Command::SetEmojiCatalogue { enabled: true });
        press(&mut app, pair(egui::Key::E, "e"));
        assert!(app.emoji_ai.enabled);
        assert!(ctx.memory(|m| m.has_focus(search)));
    }

    #[test]
    fn ctrl_t_toggles_shelf_search_focus_without_opening_tags() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let mut settings: katran::settings::Settings =
            serde_json::from_value(app.call(Command::GetSettings)).unwrap();
        settings.search_keyboard_only = true;
        app.call(Command::SetSettings { settings });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::T, egui::Modifiers::CTRL);
        assert!(ctx.memory(|m| m.has_focus(egui::Id::new("shelf-search"))));
        assert!(app.search_keyboard_only);
        assert!(!app.tag_menu.open);
        assert!(!app.pinned_ui.open);
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::T,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::CTRL,
                }],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        frame(&mut app, &ctx, egui::Key::T, egui::Modifiers::CTRL);
        assert!(!ctx.memory(|m| m.has_focus(egui::Id::new("shelf-search"))));
        assert!(!app.tag_menu.open);
    }
    #[test]
    fn folder_modal_history_and_keyboard_do_not_leak() {
        let root = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::ChooseFolder {
            path: folder.path().into(),
        });
        app.state = app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(
            &mut app,
            &ctx,
            egui::Key::K,
            egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
        );
        assert!(app.workspace.open);
        frame(&mut app, &ctx, egui::Key::Num2, egui::Modifiers::NONE);
        assert_eq!(app.call(Command::Interaction)["tab"], "images");
        frame(&mut app, &ctx, egui::Key::H, egui::Modifiers::CTRL);
        frame(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(!app.workspace.open);
        let state = app.call(Command::Interaction);
        assert_eq!(state["tab"], "folder");
        assert_eq!(
            state["folder_path"].as_str().map(PathBuf::from),
            Some(folder.path().canonicalize().unwrap())
        );
    }
    #[test]
    fn period_toggles_pinned_view_and_preserves_text_input() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        let release_period = |ctx: &egui::Context, app: &mut Shelf| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: egui::Key::Period,
                        physical_key: None,
                        pressed: false,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            output.textures_delta.clear();
        };
        frame(&mut app, &ctx, egui::Key::Period, egui::Modifiers::NONE);
        assert_eq!(app.call(Command::Interaction)["pinned_only"], true);
        release_period(&ctx, &mut app);
        frame(&mut app, &ctx, egui::Key::Period, egui::Modifiers::NONE);
        assert_eq!(app.call(Command::Interaction)["pinned_only"], false);

        release_period(&ctx, &mut app);
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("shelf-search")));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(940.0, 680.0),
                )),
                events: vec![
                    egui::Event::Key {
                        key: egui::Key::Period,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::Text(".".into()),
                ],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        assert_eq!(app.query, ".");
        assert_eq!(app.call(Command::Interaction)["pinned_only"], false);

        release_period(&ctx, &mut app);
        ctx.memory_mut(|m| m.surrender_focus(egui::Id::new("shelf-search")));
        app.actions = true;
        frame(&mut app, &ctx, egui::Key::Period, egui::Modifiers::NONE);
        assert_eq!(app.call(Command::Interaction)["pinned_only"], false);
    }

    #[test]
    fn tag_menu_search_owns_digits_and_does_not_switch_tabs() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::Slash, egui::Modifiers::NONE);
        assert!(app.tag_menu.open);
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("tag-menu-search")));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(940.0, 680.0),
                )),
                events: vec![
                    egui::Event::Key {
                        key: egui::Key::Num2,
                        physical_key: Some(egui::Key::Num2),
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::Text("2".into()),
                ],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        assert_eq!(app.tag_menu.query, "2");
        assert_eq!(app.call(Command::Interaction)["tab"], "images");
        assert!(app.tag_menu.open);
    }

    #[test]
    fn slash_then_digit_filters_tag_without_switching_category() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::Slash, egui::Modifiers::NONE);
        assert!(app.tag_menu.open);
        frame(&mut app, &ctx, egui::Key::Num1, egui::Modifiers::NONE);
        let state = app.call(Command::Interaction);
        assert_eq!(state["tab"], "images");
        assert_eq!(state["tag_slot_filter"], 1);
        assert!(!app.tag_menu.open);
    }

    #[test]
    fn shift_digit_assigns_selected_pin_and_second_slash_clears_only_tag_filter() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let id = app.call(Command::IngestBytes {
            name: "tagged.png".into(),
            bytes: vec![1],
            source: "test".into(),
        })["id"]
            .as_i64()
            .unwrap();
        app.call(Command::TogglePins { ids: vec![id] });
        app.refresh();
        app.call(Command::SetVisible { ids: vec![id] });
        app.state = app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::Slash, egui::Modifiers::NONE);
        assert!(app.tag_menu.open);
        frame(&mut app, &ctx, egui::Key::Num1, egui::Modifiers::SHIFT);
        assert_eq!(app.call(Command::GetTagSlot { id })["slot"], 1);
        assert!(app.call(Command::Interaction)["tag_slot_filter"].is_null());
        assert!(!app.tag_menu.open);
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Num1,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        app.call(Command::TogglePinnedView);
        let release_slash = |app: &mut Shelf| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: egui::Key::Slash,
                        physical_key: None,
                        pressed: false,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            output.textures_delta.clear();
        };
        release_slash(&mut app);
        frame(&mut app, &ctx, egui::Key::Slash, egui::Modifiers::NONE);
        assert!(
            app.tag_menu.open,
            "second open should keep the tag menu active"
        );
        frame(&mut app, &ctx, egui::Key::Num1, egui::Modifiers::NONE);
        let filtered = app.call(Command::Interaction);
        assert_eq!(filtered["tag_slot_filter"], 1);
        assert_eq!(filtered["pinned_only"], true);
        release_slash(&mut app);
        frame(&mut app, &ctx, egui::Key::Slash, egui::Modifiers::NONE);
        assert!(app.tag_menu.open);
        release_slash(&mut app);
        frame(&mut app, &ctx, egui::Key::Slash, egui::Modifiers::NONE);
        let cleared = app.call(Command::Interaction);
        assert!(cleared["tag_slot_filter"].is_null());
        assert_eq!(cleared["pinned_only"], true);
        assert!(!app.tag_menu.open);
    }

    #[test]
    fn repeated_digit_switches_pins_and_selects_the_first_result() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let id = app.call(Command::IngestBytes {
            name: "pinned.png".into(),
            bytes: vec![1],
            source: "test".into(),
        })["id"]
            .as_i64()
            .unwrap();
        app.call(Command::TogglePins { ids: vec![id] });
        let unpinned = app.call(Command::IngestBytes {
            name: "unpinned.png".into(),
            bytes: vec![2],
            source: "test".into(),
        })["id"]
            .as_i64()
            .unwrap();
        app.refresh();
        app.call(Command::SetVisible {
            ids: vec![unpinned, id],
        });
        app.state = app.call(Command::Select {
            id: unpinned,
            mode: SelectionMode::Replace,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::Num1, egui::Modifiers::NONE);
        assert_eq!(app.state["tab"], "images");
        assert_eq!(app.state["pinned_only"], true);
        assert_eq!(app.state["selected"], serde_json::json!([id]));
        assert_eq!(app.state["cursor"], id);
        assert!(app.events.iter().any(|item| item["id"] == id));
        // A second physical press follows key release; holding a key must not toggle repeatedly.
        let mut released = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Num1,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        released.textures_delta.clear();
        frame(&mut app, &ctx, egui::Key::Num1, egui::Modifiers::NONE);
        assert_eq!(app.state["pinned_only"], false);
        assert_eq!(app.state["selected"], serde_json::json!([unpinned]));
    }
    #[cfg(windows)]
    #[test]
    fn cut_then_tab_and_paste_moves_synthetic_file() {
        struct StableClipboard;
        impl katran::clipboard_files::Source for StableClipboard {
            fn sequence(&self) -> u32 {
                42
            }
            fn files(&self) -> katran::Result<Vec<PathBuf>> {
                panic!("staged cut should not read external files");
            }
        }
        let root = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.api
            .as_mut()
            .unwrap()
            .set_clipboard_files_source(Box::new(StableClipboard));
        app.call(Command::ChooseFolder {
            path: folder.path().into(),
        });
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let id = app.call(Command::IngestBytes {
            name: "synthetic.png".into(),
            bytes: b"synthetic bytes".to_vec(),
            source: "test".into(),
        })["id"]
            .as_i64()
            .unwrap();
        app.refresh();
        app.call(Command::SetVisible { ids: vec![id] });
        app.state = app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::X, egui::Modifiers::CTRL);
        assert!(
            app.message.contains("Подготовлено к перемещению"),
            "cut was not staged: {} state: {}",
            app.message,
            app.state
        );
        assert_eq!(app.call(Command::Get { id })["id"], id);
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
        assert_eq!(app.state["tab"], "folder");
        frame(&mut app, &ctx, egui::Key::V, egui::Modifiers::CTRL);
        let outputs: Vec<_> = std::fs::read_dir(folder.path())
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(
            outputs.len(),
            1,
            "paste receipt: {}; state: {}; outputs: {:?}",
            app.message,
            app.state,
            outputs
        );
        assert_eq!(
            outputs[0].file_name().unwrap(),
            "synthetic.png",
            "paste receipt: {}",
            app.message
        );
        assert_eq!(std::fs::read(&outputs[0]).unwrap(), b"synthetic bytes");
        assert!(app.message.contains("перемещено"));
        assert!(app.call(Command::Get { id }).is_null());
    }
    #[test]
    fn tab_after_window_refocus_ignores_stale_widget_focus() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.state = app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        fn dispatch(app: &mut Shelf, ctx: &egui::Context, mut input: egui::RawInput) {
            eframe::App::raw_input_hook(app, ctx, &mut input);
            let mut output = ctx.run_ui(input, |ui| app.render(ui));
            output.textures_delta.clear();
        }
        dispatch(&mut app, &ctx, egui::RawInput::default());
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("some-button")));
        dispatch(
            &mut app,
            &ctx,
            egui::RawInput {
                focused: false,
                events: vec![egui::Event::WindowFocused(false)],
                ..Default::default()
            },
        );
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("shelf-search")));
        dispatch(
            &mut app,
            &ctx,
            egui::RawInput {
                focused: true,
                events: vec![egui::Event::WindowFocused(true)],
                ..Default::default()
            },
        );
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        dispatch(&mut app, &ctx, input);
        assert_eq!(app.call(Command::Interaction)["tab"], "folder");
    }
    #[test]
    fn refocus_preserves_deliberate_search_and_modal_tab_input() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        let mut first = egui::RawInput::default();
        eframe::App::raw_input_hook(&mut app, &ctx, &mut first);
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("shelf-search")));
        let mut loss = egui::RawInput {
            focused: false,
            ..Default::default()
        };
        eframe::App::raw_input_hook(&mut app, &ctx, &mut loss);
        ctx.memory_mut(|m| m.surrender_focus(egui::Id::new("shelf-search")));
        let mut gain = egui::RawInput {
            focused: true,
            ..Default::default()
        };
        eframe::App::raw_input_hook(&mut app, &ctx, &mut gain);
        assert!(ctx.memory(|m| m.has_focus(egui::Id::new("shelf-search"))));
        let tab = || egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut local = tab();
        eframe::App::raw_input_hook(&mut app, &ctx, &mut local);
        assert_eq!(local.events.len(), 1);
        assert!(app.pending_tab_action.is_none());
        ctx.memory_mut(|m| m.surrender_focus(egui::Id::new("shelf-search")));
        app.actions = true;
        let mut modal = tab();
        eframe::App::raw_input_hook(&mut app, &ctx, &mut modal);
        assert_eq!(modal.events.len(), 1);
        assert!(app.pending_tab_action.is_none());
    }
    #[test]
    fn category_arrows_leave_pinned_even_at_boundary() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        app.state = app.call(Command::SelectTabPosition { position: 1 });
        assert_eq!(app.state["pinned_only"], true);
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(
            &mut app,
            &ctx,
            egui::Key::ArrowRight,
            egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
        );
        assert_eq!(app.state["tab"], "screenshots");
        assert_eq!(app.state["pinned_only"], false);
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        app.state = app.call(Command::SelectTabPosition { position: 1 });
        frame(
            &mut app,
            &ctx,
            egui::Key::ArrowLeft,
            egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
        );
        assert_eq!(app.state["tab"], "images");
        assert_eq!(app.state["pinned_only"], false);
    }
    #[test]
    fn reordering_tabs_keeps_the_active_shelf_visible() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.state = app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let event = serde_json::json!({"id": 42, "name": "currently visible"});
        app.events = vec![event.clone()];
        let ctx = egui::Context::default();
        app.apply_tab_bar_command(
            Command::MoveTab {
                tab: katran::interaction::ShelfTab::Downloads,
                index: 0,
            },
            &ctx,
        );
        assert_eq!(app.state["tab"], "images");
        assert_eq!(app.events, vec![event]);
    }

    #[test]
    fn repeated_tab_and_positional_shortcuts_follow_api_order() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::MoveTab {
            tab: katran::interaction::ShelfTab::Downloads,
            index: 0,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::Num1, egui::Modifiers::NONE);
        assert_eq!(app.state["tab"], "downloads");
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::A,
                physical_key: Some(egui::Key::Num2),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.render(ui));
        output.textures_delta.clear();
        assert_eq!(app.state["tab"], "images");
        app.call(Command::SelectTabPosition { position: 1 });
        for expected in ["folder", "downloads", "folder", "downloads"] {
            // A focusable button must never trap repeated tab toggling.
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("button-focus")));
            frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
            assert_eq!(app.state["tab"], expected);
        }
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::SHIFT);
        assert_eq!(app.state["tab"], "downloads");
        frame(&mut app, &ctx, egui::Key::F12, egui::Modifiers::NONE);
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("shelf-search")));
        frame(&mut app, &ctx, egui::Key::Num2, egui::Modifiers::NONE);
        assert_eq!(app.state["tab"], "downloads");
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
        assert_eq!(app.state["tab"], "downloads");
    }
    #[test]
    fn tab_shortcuts_queue_while_dispatcher_is_busy() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::Num1, egui::Modifiers::NONE);
        let api = app.api.take().unwrap();
        let (tx, rx) = mpsc::channel();
        app.job = Some(UiJob::UnavailableTransport(rx));
        frame(&mut app, &ctx, egui::Key::Num3, egui::Modifiers::NONE);
        assert_eq!(app.pending_tab_action.as_deref(), Some("tab_position_3"));
        tx.send((api, serde_json::json!({"ok":true,"result":{}}), false))
            .unwrap();
        frame(&mut app, &ctx, egui::Key::F12, egui::Modifiers::NONE);
        assert_eq!(app.state["tab"], "downloads");
    }
    #[test]
    fn settings_shortcut_uses_rebound_catalogue_in_palette() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetShortcut {
            id: "settings".into(),
            binding: Some("F8".into()),
            replace: false,
            reset: false,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::Comma, egui::Modifiers::CTRL);
        assert_eq!(app.call(Command::Interaction)["settings_open"], false);
        app.actions = true;
        frame(&mut app, &ctx, egui::Key::F8, egui::Modifiers::NONE);
        assert_eq!(app.call(Command::Interaction)["settings_open"], true);
        frame(&mut app, &ctx, egui::Key::Comma, egui::Modifiers::CTRL);
        assert_eq!(app.call(Command::Interaction)["settings_open"], false);
    }
    #[test]
    fn settings_window_keeps_main_shelf_navigation_available() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        app.call(Command::ShowSettings);
        let original_tab = app.call(Command::Interaction)["tab"].clone();
        frame(&mut app, &ctx, egui::Key::Num2, egui::Modifiers::NONE);
        assert_ne!(app.call(Command::Interaction)["tab"], original_tab);
        frame(&mut app, &ctx, egui::Key::Period, egui::Modifiers::NONE);
        assert_eq!(app.call(Command::Interaction)["pinned_only"], true);
        frame(&mut app, &ctx, egui::Key::K, egui::Modifiers::CTRL);
        assert!(app.actions);
        assert_eq!(app.call(Command::Interaction)["settings_open"], true);
    }
    #[test]
    fn ctrl_alt_up_moves_the_selected_pin_through_actions() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let mut ids = Vec::new();
        for n in 0..2 {
            ids.push(
                app.call(Command::IngestBytes {
                    name: format!("pin-{n}.png"),
                    bytes: vec![n],
                    source: "test".into(),
                })["id"]
                    .as_i64()
                    .unwrap(),
            );
        }
        app.call(Command::TogglePins { ids: ids.clone() });
        app.call(Command::SetSort {
            mode: katran::sorting::SortMode::Pinned,
            reverse: false,
            seed: None,
        });
        app.refresh();
        app.call(Command::SetVisible { ids: ids.clone() });
        app.call(Command::Select {
            id: ids[1],
            mode: SelectionMode::Replace,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(
            &mut app,
            &ctx,
            egui::Key::ArrowUp,
            egui::Modifiers::CTRL | egui::Modifiers::ALT,
        );
        let page = app.call(Command::BrowseShelfSorted {
            query: String::new(),
            limit: 10,
            cursor: None,
        });
        assert_eq!(page["events"][0]["id"], ids[1]);
        let selection = app.call(Command::Interaction);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(940.0, 680.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::ArrowUp,
                physical_key: None,
                pressed: true,
                repeat: true,
                modifiers: egui::Modifiers::CTRL | egui::Modifiers::ALT,
            }],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.render(ui));
        output.textures_delta.clear();
        let after = app.call(Command::Interaction);
        assert_eq!(after["selected"], selection["selected"]);
        assert_eq!(after["cursor"], selection["cursor"]);
        let page = app.call(Command::BrowseShelfSorted {
            query: String::new(),
            limit: 10,
            cursor: None,
        });
        assert_eq!(page["events"][0]["id"], ids[1]);
    }
    #[test]
    fn background_sharex_notifies_and_commits_without_repeated_scans() {
        let root = tempfile::tempdir().unwrap();
        let shots = tempfile::tempdir().unwrap();
        let folder = shots.path().to_path_buf();
        image::RgbaImage::new(2, 2)
            .save(folder.join("synthetic.png"))
            .unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Screenshots,
        });
        let mut settings: katran::settings::Settings =
            serde_json::from_value(app.call(Command::GetSettings)).unwrap();
        settings.sharex_folder = Some(folder);
        app.call(Command::SetSettings { settings });
        let ctx = egui::Context::default();
        let deadline = Instant::now() + Duration::from_secs(3);
        while (app.events.len() != 1 || app.job.is_some()) && Instant::now() < deadline {
            app.finish_job();
            app.source_tick(&ctx);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(app.events.len(), 1, "{}", app.message);
        assert!(app.job.is_none());
        // Idle queue ticks do not rescan or refresh the list.
        app.events.clear();
        for _ in 0..5 {
            app.source_tick(&ctx);
            app.finish_job();
        }
        assert!(app.events.is_empty());
    }
    #[test]
    fn deleting_screenshot_group_requires_confirmation_before_removing_originals() {
        let root = tempfile::tempdir().unwrap();
        let shots = tempfile::tempdir().unwrap();
        let original = shots.path().join("synthetic.png");
        image::RgbaImage::new(2, 2).save(&original).unwrap();
        let mut app = test_shelf(root.path());
        struct SyntheticTrash {
            root: PathBuf,
            count: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        }
        impl katran::downloads::Trash for SyntheticTrash {
            fn recycle(&self, path: &std::path::Path) -> katran::Result<()> {
                let resolved = path.canonicalize()?;
                assert!(resolved.starts_with(&self.root));
                assert!(resolved.components().any(|c| {
                    c.as_os_str()
                        .to_string_lossy()
                        .starts_with(".katran-recovery-")
                }));
                self.count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                std::fs::remove_file(resolved)?;
                Ok(())
            }
        }
        let recycled = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        app.api
            .as_mut()
            .unwrap()
            .set_trash(Box::new(SyntheticTrash {
                root: shots.path().canonicalize().unwrap(),
                count: recycled.clone(),
            }));
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Screenshots,
        });
        let mut settings: katran::settings::Settings =
            serde_json::from_value(app.call(Command::GetSettings)).unwrap();
        settings.sharex_folder = Some(shots.path().to_path_buf());
        app.call(Command::SetSettings { settings });
        let second = shots.path().join("second.png");
        image::RgbaImage::new(3, 2).save(&second).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut source_ids = Vec::new();
        while source_ids.len() < 2 {
            let result = app.call(Command::PollSources { limit: 8 });
            for item in result["items"].as_array().unwrap() {
                if let Some(id) = item["event"]["id"].as_i64() {
                    source_ids.push(id);
                }
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        let id = source_ids[0];
        let second_id = source_ids[1];
        app.refresh();
        app.call(Command::SetVisible {
            ids: vec![id, second_id],
        });
        app.state = app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        app.state = app.call(Command::Select {
            id: second_id,
            mode: SelectionMode::Toggle,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::Delete, egui::Modifiers::NONE);
        assert_eq!(app.pending_delete, vec![id, second_id]);
        assert!(app.pending_delete_originals);
        assert!(original.is_file(), "Delete must only request confirmation");
        assert!(second.is_file());
        assert_eq!(app.events.len(), 2);
        // An ordinary frame must retain the original while displaying the warning.
        fn contains(shape: &egui::Shape, text: &str) -> bool {
            match shape {
                egui::Shape::Text(shape) => shape.galley.text().contains(text),
                egui::Shape::Vec(shapes) => shapes.iter().any(|shape| contains(shape, text)),
                _ => false,
            }
        }
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(940.0, 680.0),
                )),
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        assert!(
            output
                .shapes
                .iter()
                .any(|shape| contains(&shape.shape, "перемещены в корзину Windows"))
        );
        output.textures_delta.clear();
        assert!(original.is_file());
        assert!(second.is_file());
        frame(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(app.pending_delete.is_empty());
        assert!(!original.exists());
        assert!(!second.exists());
        assert_eq!(recycled.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert!(app.events.is_empty());
        // Partial and complete per-item failures must remain visible to the owner.
        app.action_result(serde_json::json!({"deleted":1,"original_files":true,"items":[{"ok":true,"id":1},{"ok":false,"id":2,"error":{"message":"source changed"}}]}));
        assert!(app.message.contains("Удалено объектов: 1"));
        assert!(app.message.contains("#2: source changed"));
        app.action_result(serde_json::json!({"deleted":0,"original_files":true,"items":[{"ok":false,"id":2,"error":{"message":"source changed"}}]}));
        assert!(app.message.contains("#2: source changed"));
    }
    #[test]
    fn reports_individual_errors_and_pending_cleanup() {
        let items = serde_json::json!([{ "id": 4, "ok": false, "error": "disk full" }, { "path": "x.png", "ok": false, "error": { "message": "missing" } }, { "ok": true }]);
        assert_eq!(item_failures(&items), "#4: disk full; x.png: missing");
        assert!(
            cleanup_message(&serde_json::json!({"cleanup_pending": ["blocked"]}))
                .contains("blocked")
        );
    }
    #[test]
    fn settings_window_does_not_block_main_window_copy() {
        struct Sink(std::sync::Arc<std::sync::Mutex<Vec<String>>>);
        impl katran::text_fragments::ClipboardSink for Sink {
            fn write(&self, text: &str) -> katran::Result<u32> {
                self.0.lock().unwrap().push(text.into());
                Ok(42)
            }
        }
        struct Source;
        impl katran::clipboard_files::Source for Source {
            fn sequence(&self) -> u32 {
                41
            }
            fn files(&self) -> katran::Result<Vec<PathBuf>> {
                Ok(vec![])
            }
        }
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let writes = std::sync::Arc::new(std::sync::Mutex::new(vec![
            "synthetic ShareX screenshot".to_owned(),
        ]));
        app.api
            .as_mut()
            .unwrap()
            .set_text_clipboard_sink(Box::new(Sink(writes.clone())));
        app.api
            .as_mut()
            .unwrap()
            .set_clipboard_files_source(Box::new(Source));
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Text,
            enabled: true,
        });
        let id = app.call(Command::IngestText {
            text: "selected text".into(),
            source: "test".into(),
        })["id"]
            .as_i64()
            .unwrap();
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Text,
        });
        app.refresh();
        app.call(Command::SetVisible { ids: vec![id] });
        app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        app.call(Command::ShowSettings);
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::C, egui::Modifiers::CTRL);
        assert_eq!(
            writes.lock().unwrap().last().unwrap(),
            "selected text",
            "message={} state={}",
            app.message,
            app.state
        );
        assert_eq!(app.call(Command::Interaction)["settings_open"], true);
        let count = writes.lock().unwrap().len();
        let mut released = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::C,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::CTRL,
                }],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        released.textures_delta.clear();
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("shelf-search")));
        frame(&mut app, &ctx, egui::Key::C, egui::Modifiers::CTRL);
        assert_eq!(
            writes.lock().unwrap().len(),
            count,
            "text editing must own copy"
        );
    }
    #[test]
    fn quicklook_ack_does_not_replace_status_with_a_notification() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.message = "existing result".into();
        app.action_result(serde_json::json!({"backend":"quicklook","requested":true}));
        assert_eq!(app.message, "existing result");
    }
    #[test]
    fn experimental_theme_keeps_shell_geometry_and_standard_returns() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        for n in 0..4 {
            app.call(Command::IngestBytes {
                name: format!("image{n}.png"),
                bytes: vec![n],
                source: "test".into(),
            });
        }
        app.refresh();
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        let standard = visible_landmarks(&mut app, &ctx);
        app.call(Command::SetTheme {
            theme: katran::theme::ThemePreferences {
                preset: katran::theme::Preset::BlueExperimental,
                accent: None,
                decoration: true,
                lily_background: None,
                custom_background: None,
                glass: false,
                compact_header: false,
                optical_strength: 0,
                ..Default::default()
            },
        });
        let blue = visible_landmarks(&mut app, &ctx);
        assert_eq!(blue, standard, "theme must not move the existing controls");
        app.call(Command::SetTheme {
            theme: Default::default(),
        });
        assert_eq!(visible_landmarks(&mut app, &ctx), standard);
    }
    #[test]
    fn table_copy_status_reports_partial_formats_and_item_failure() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.action_result(serde_json::json!({"table_copied":false,"merged":true,"html_written":false,"text_written":true,"warnings":["synthetic HTML failure"]}));
        assert!(app.message.contains("значения с табуляциями"));
        assert!(app.message.contains("synthetic HTML failure"));
        app.action_result(serde_json::json!({"table_copied":false,"merged":false,"items":[{"id":5,"ok":false,"error":{"message":"stale table"}}]}));
        assert!(app.message.contains("#5: stale table"));
        app.action_result(
            serde_json::json!({"table_copied":true,"table_count":2,"row_count":5,"column_count":3}),
        );
        assert!(app.message.contains("2 · 5 × 3"));
    }
    fn visible_landmarks(app: &mut Shelf, ctx: &egui::Context) -> Vec<egui::Pos2> {
        fn find(shape: &egui::Shape, needle: &str) -> Option<egui::Pos2> {
            match shape {
                egui::Shape::Text(text) if text.galley.text().contains(needle) => Some(text.pos),
                egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, needle)),
                _ => None,
            }
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(940.0, 680.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.render(ui));
        output.textures_delta.clear();
        let positions = ["Katran ·", "Actions  Ctrl K", "image3.png"]
            .iter()
            .map(|needle| {
                output
                    .shapes
                    .iter()
                    .find_map(|shape| find(&shape.shape, needle))
                    .expect("layout landmark must be painted")
            })
            .collect();
        output.textures_delta.clear();
        positions
    }
    struct NoTransferClipboard;
    impl katran::clipboard_files::Source for NoTransferClipboard {
        fn sequence(&self) -> u32 {
            panic!("Shift+Tab must not read clipboard");
        }
        fn files(&self) -> katran::Result<Vec<PathBuf>> {
            panic!("Shift+Tab must not read clipboard");
        }
    }
    #[test]
    fn shift_tab_transfers_and_imports_without_clipboard() {
        fn release_tab(app: &mut Shelf, ctx: &egui::Context, modifiers: egui::Modifiers) {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: egui::Key::Tab,
                        physical_key: None,
                        pressed: false,
                        repeat: false,
                        modifiers,
                    }],
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            output.textures_delta.clear();
        }
        let root = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let png = tempfile::tempdir().unwrap();
        let png_path = png.path().join("sample.png");
        image::RgbaImage::new(2, 2).save(&png_path).unwrap();
        let mut app = test_shelf(root.path());
        struct SyntheticTrash(PathBuf);
        impl katran::downloads::Trash for SyntheticTrash {
            fn recycle(&self, path: &std::path::Path) -> katran::Result<()> {
                let resolved = path.canonicalize()?;
                assert!(resolved.starts_with(&self.0));
                std::fs::remove_file(resolved)?;
                Ok(())
            }
        }
        app.api.as_mut().unwrap().set_trash(Box::new(SyntheticTrash(
            folder.path().canonicalize().unwrap(),
        )));
        app.api
            .as_mut()
            .unwrap()
            .set_clipboard_files_source(Box::new(NoTransferClipboard));
        app.call(Command::ChooseFolder {
            path: folder.path().into(),
        });
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let id = app.call(Command::IngestBytes {
            name: "sample.png".into(),
            bytes: std::fs::read(png_path).unwrap(),
            source: "synthetic".into(),
        })["id"]
            .as_i64()
            .unwrap();
        app.call(Command::TogglePins { ids: vec![id] });
        app.refresh();
        app.call(Command::SetVisible { ids: vec![id] });
        app.state = app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
        assert_eq!(app.state["tab"], "folder");
        assert!(
            !folder.path().join("sample.png").exists(),
            "plain Tab must not transfer"
        );
        release_tab(&mut app, &ctx, egui::Modifiers::NONE);
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
        assert_eq!(app.state["tab"], "images");
        release_tab(&mut app, &ctx, egui::Modifiers::NONE);
        app.call(Command::SetVisible { ids: vec![id] });
        app.state = app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::SHIFT);
        assert_eq!(app.state["tab"], "folder", "{}", app.message);
        assert!(folder.path().join("sample.png").exists(), "{}", app.message);
        assert_eq!(
            app.call(Command::Get { id })["id"],
            id,
            "pinned source stays"
        );
        let page = app.call(Command::BrowseShelfSorted {
            query: "".into(),
            limit: 100,
            cursor: None,
        });
        let folder_id = page["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == "sample.png")
            .unwrap()["id"]
            .as_i64()
            .unwrap();
        app.call(Command::SetVisible {
            ids: vec![folder_id],
        });
        app.state = app.call(Command::Select {
            id: folder_id,
            mode: SelectionMode::Replace,
        });
        release_tab(&mut app, &ctx, egui::Modifiers::SHIFT);
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::SHIFT);
        assert_eq!(app.state["tab"], "images", "{}", app.message);
        assert!(
            !folder.path().join("sample.png").exists(),
            "Shift+Tab moves the Folder original after import: {}",
            app.message
        );
        assert!(
            app.events
                .iter()
                .any(|v| v["id"].as_i64().is_some_and(|n| n > 0))
        );
    }
    #[test]
    fn shift_tab_without_folder_preserves_selection_and_text_input() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.api
            .as_mut()
            .unwrap()
            .set_clipboard_files_source(Box::new(NoTransferClipboard));
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let id = app.call(Command::IngestBytes {
            name: "test.png".into(),
            bytes: vec![1],
            source: "synthetic".into(),
        })["id"]
            .as_i64()
            .unwrap();
        app.refresh();
        app.call(Command::SetVisible { ids: vec![id] });
        app.state = app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::SHIFT);
        assert_eq!(app.state["tab"], "images");
        assert_eq!(app.state["selected"], serde_json::json!([id]));
        assert!(!app.message.is_empty(), "missing folder must be reported");
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("shelf-search")));
        let mut released = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::SHIFT,
                }],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        released.textures_delta.clear();
        app.message.clear();
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::SHIFT);
        assert!(app.message.is_empty(), "text editing must retain Shift+Tab");
        assert_eq!(
            app.call(Command::Interaction)["selected"],
            serde_json::json!([id])
        );
    }
    #[test]
    fn compact_blue_header_removes_title_row_but_keeps_search_and_tabs() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.render(ui));
        out.textures_delta.clear();
        let before = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("test-header-rect")))
            .unwrap();
        app.call(Command::SetTheme {
            theme: katran::theme::ThemePreferences {
                preset: katran::theme::Preset::BlueExperimental,
                ..Default::default()
            },
        });
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.render(ui));
        out.textures_delta.clear();
        let after = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("test-header-rect")))
            .unwrap();
        assert!(after.height() < before.height());
        assert!(ctx.memory(|m| m.focused()).is_none());
    }
    #[test]
    fn sort_modal_owns_tab_transfer_and_paste_keys_before_early_handlers() {
        let root = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.api
            .as_mut()
            .unwrap()
            .set_clipboard_files_source(Box::new(NoTransferClipboard));
        app.call(Command::ChooseFolder {
            path: folder.path().into(),
        });
        let e = app.call(Command::IngestBytes {
            name: "stay.png".into(),
            bytes: vec![1, 2, 3],
            source: "synthetic".into(),
        });
        let id = e["id"].as_i64().unwrap();
        app.refresh();
        app.call(Command::SetVisible { ids: vec![id] });
        app.state = app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        app.sorting_input.open();
        let tab = app.state["tab"].clone();
        let mut input = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: Some(egui::Key::Tab),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        eframe::App::raw_input_hook(&mut app, &ctx, &mut input);
        assert!(app.pending_tab_action.is_none());
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::SHIFT);
        frame(&mut app, &ctx, egui::Key::V, egui::Modifiers::CTRL);
        frame(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::CTRL);
        assert_eq!(app.state["tab"], tab);
        assert!(app.sorting_input.is_open());
        assert!(std::path::Path::new(e["path"].as_str().unwrap()).exists());
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    }
    #[test]
    fn comma_and_tab_in_one_frame_open_sort_without_switching_context() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        let before = app.call(Command::Interaction)["tab"].clone();
        let mut input = egui::RawInput {
            events: [egui::Key::Comma, egui::Key::Tab]
                .into_iter()
                .map(|key| egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .collect(),
            ..Default::default()
        };
        eframe::App::raw_input_hook(&mut app, &ctx, &mut input);
        let mut output = ctx.run_ui(input, |ui| app.render(ui));
        output.textures_delta.clear();
        assert_eq!(app.state["tab"], before);
        assert!(app.sorting_input.is_open());
        assert!(app.pending_tab_action.is_none());
    }
    #[test]
    fn ctrl_tab_copies_repeatedly_without_losing_selection_or_reading_clipboard() {
        let root = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.api
            .as_mut()
            .unwrap()
            .set_clipboard_files_source(Box::new(NoTransferClipboard));
        app.call(Command::ChooseFolder {
            path: folder.path().into(),
        });
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let e = app.call(Command::IngestBytes {
            name: "copy.png".into(),
            bytes: vec![1, 2, 3],
            source: "synthetic".into(),
        });
        let id = e["id"].as_i64().unwrap();
        app.refresh();
        app.call(Command::SetVisible { ids: vec![id] });
        app.state = app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.render(ui));
        output.textures_delta.clear();
        for _ in 0..3 {
            let key = |pressed| egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: Some(egui::Key::Tab),
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            };
            let mut input = egui::RawInput {
                events: vec![key(true)],
                ..Default::default()
            };
            eframe::App::raw_input_hook(&mut app, &ctx, &mut input);
            let mut output = ctx.run_ui(input, |ui| app.render(ui));
            output.textures_delta.clear();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![key(false)],
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            output.textures_delta.clear();
            assert_eq!(app.state["tab"], "images");
            assert_eq!(app.state["selected"][0], id);
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.job.is_some() || !app.pending_transfer_copies.is_empty() {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.render(ui));
            output.textures_delta.clear();
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(
            std::fs::read_dir(folder.path())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.path().is_file())
                .count(),
            3
        );
        assert!(std::path::Path::new(e["path"].as_str().unwrap()).exists());
    }
    #[test]
    fn sort_notice_obeys_preference_and_expiry_without_focus() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        app.run("sort_arrival_reverse".into(), &ctx);
        assert!(app.sort_notice.is_some());
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.sort_notice(ui.ctx()));
        output.textures_delta.clear();
        assert!(ctx.memory(|m| m.focused()).is_none());
        app.sort_notice = Some(("expired".into(), Instant::now() - Duration::from_secs(3)));
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.sort_notice(ui.ctx()));
        output.textures_delta.clear();
        assert!(app.sort_notice.is_none());
        let mut settings: katran::settings::Settings =
            serde_json::from_value(app.call(Command::GetSettings)).unwrap();
        settings.sort_notifications = false;
        app.call(Command::SetSettings { settings });
        app.run("sort_arrival".into(), &ctx);
        assert!(app.sort_notice.is_none());
    }
    #[test]
    fn right_click_on_card_selects_it_and_opens_the_actions_palette() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let id = app.call(Command::IngestBytes {
            name: "image3.png".into(),
            bytes: vec![3],
            source: "test".into(),
        })["id"]
            .as_i64()
            .unwrap();
        app.refresh();
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(940.0, 680.0));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        let pos = ctx.data(|data| {
            data.get_temp::<Vec<egui::Rect>>(egui::Id::new("test-shelf-card-rects"))
                .unwrap()[0]
                .center()
        });
        for pressed in [true, false] {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events: vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Secondary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.render(ui));
            output.textures_delta.clear();
        }
        assert_eq!(app.selected_ids(), vec![id]);
        assert!(app.actions);
        assert_eq!(
            ctx.data(|data| data.get_temp::<egui::Pos2>(egui::Id::new("item-actions-anchor"))),
            Some(pos)
        );
    }

    #[test]
    fn actions_popup_tracks_actual_status_bar_trigger() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        app.actions = true;
        for size in [egui::vec2(940.0, 680.0), egui::vec2(620.0, 480.0)] {
            for _ in 0..3 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| app.render(ui),
                );
                output.textures_delta.clear();
            }
            let trigger = ctx
                .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("actions-button-rect")))
                .unwrap();
            let popup = ctx
                .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("test-actions-popup-rect")))
                .unwrap();
            assert!(
                popup.bottom() <= trigger.top() - 4.0,
                "{popup:?} must stay above {trigger:?}"
            );
            assert!(
                (popup.right() - trigger.right()).abs() <= 2.0,
                "right edges: {popup:?} / {trigger:?}"
            );
        }
    }
    #[test]
    fn folder_header_keeps_category_geometry_with_long_status_and_recovery() {
        fn panel_sizes(app: &mut Shelf, ctx: &egui::Context, size: egui::Vec2) -> (f32, f32) {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.render(ui));
            output.textures_delta.clear();
            let header =
                ctx.data(|data| data.get_temp::<egui::Rect>(egui::Id::new("test-header-rect")));
            let footer =
                ctx.data(|data| data.get_temp::<egui::Rect>(egui::Id::new("test-footer-rect")));
            (
                header.expect("header layout recorded").height(),
                footer.expect("footer layout recorded").height(),
            )
        }
        let root = tempfile::tempdir().unwrap();
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("long-folder-name-".repeat(5));
        std::fs::create_dir(&folder).unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        let normal = panel_sizes(&mut app, &ctx, egui::vec2(940.0, 680.0));
        app.call(Command::ChooseFolder { path: folder });
        app.message = "ошибка с длинным путём ".repeat(50);
        app.workspace.recovery = Some((0..30).map(|i| serde_json::json!({"recovery_path":format!("long-recovery-path-{i}"),"error":{"message":"synthetic"}})).collect());
        let folder_sizes = panel_sizes(&mut app, &ctx, egui::vec2(940.0, 680.0));
        assert_eq!(
            normal, folder_sizes,
            "Folder details must not change panel heights"
        );
        assert!(
            (30.0..=40.0).contains(&folder_sizes.1),
            "footer must stay compact: {:?}",
            folder_sizes
        );
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        app.call(Command::SelectTabPosition { position: 1 });
        assert_eq!(
            normal,
            panel_sizes(&mut app, &ctx, egui::vec2(940.0, 680.0)),
            "Pinned state must not change panel heights"
        );
    }
    #[test]
    fn reveal_rows_only_at_viewport_edges() {
        assert_eq!(ensure_visible_offset(300.0, 450.0, 450.0, 142.0), 300.0);
        assert_eq!(ensure_visible_offset(300.0, 450.0, 608.0, 142.0), 300.0);
        assert_eq!(ensure_visible_offset(300.0, 450.0, 616.0, 142.0), 308.0);
        assert_eq!(ensure_visible_offset(300.0, 450.0, 150.0, 142.0), 150.0);
        assert_eq!(ensure_visible_offset(0.0, 100.0, 450.0, 212.0), 450.0);
    }
    #[test]
    fn polling_keeps_deadline_and_refresh_requires_captured_items() {
        assert_eq!(poll_delay(Duration::ZERO), Duration::from_millis(250));
        assert_eq!(
            poll_delay(Duration::from_millis(200)),
            Duration::from_millis(50)
        );
        assert_eq!(poll_delay(Duration::from_secs(1)), Duration::ZERO);
        for reply in [
            serde_json::json!({"captured":0}),
            serde_json::json!({"state":"retry"}),
            Value::Null,
        ] {
            assert!(!clipboard_changed(&reply));
        }
        assert!(clipboard_changed(&serde_json::json!({"captured":1})));
    }
    #[test]
    fn keyboard_gallery_range_preview_and_actions() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Images,
        });
        // A stale visual selection must never start a native clipboard write.
        app.state = serde_json::json!({"selected": [999], "cursor": 999});
        app.run("copy".into(), &egui::Context::default());
        assert!(app.api.is_some());
        assert!(app.message.contains("устарел"));
        app.message.clear();
        for n in 0..4 {
            app.call(Command::IngestBytes {
                name: format!("image{n}.png"),
                bytes: vec![n],
                source: "test".into(),
            });
        }
        app.refresh();
        // A pending job keeps the same header, footer, and shelf geometry.
        let layout_ctx = egui::Context::default();
        ui_style::install(&layout_ctx);
        let normal = visible_landmarks(&mut app, &layout_ctx);
        let held_api = app.api.take().unwrap();
        let (pending_tx, pending_rx) = mpsc::channel();
        app.job = Some(UiJob::UnavailableTransport(pending_rx));
        app.last_poll = Instant::now() - Duration::from_secs(1);
        let busy = visible_landmarks(&mut app, &layout_ctx);
        assert_eq!(normal, busy);
        let selected_id = app.events[0]["id"].as_i64().unwrap();
        let selected_revision = app.events[0]["revision"].as_str().unwrap().to_owned();
        app.state["selected"] = serde_json::json!([selected_id]);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(940.0, 680.0),
            )),
            events: vec![egui::Event::Copy],
            ..Default::default()
        };
        let mut output = layout_ctx.run_ui(input, |ui| app.render(ui));
        output.textures_delta.clear();
        assert!(app.message.contains("очереди"));
        assert_eq!(app.pending_copy.as_ref().unwrap()[0].id, selected_id);
        // A later selection or repeated shortcut cannot replace the queued snapshot.
        app.state["selected"] = serde_json::json!([app.events[1]["id"]]);
        frame(&mut app, &layout_ctx, egui::Key::C, egui::Modifiers::CTRL);
        pending_tx
            .send((
                held_api,
                serde_json::json!({"ok": true, "result": {"captured": 0}}),
                true,
            ))
            .unwrap();
        app.finish_job();
        match app.take_queued_copy().unwrap() {
            Command::CopySmart { items } => {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].id, selected_id);
                assert_eq!(items[0].revision, selected_revision);
            }
            _ => panic!("queued copy must use the checked command"),
        }
        app.state = app.call(Command::Interaction);
        // Domain jobs retain the interactive dispatcher while work is pending.
        assert!(app.start_job(Command::Status, false, egui::Context::default()));
        assert!(app.api.is_some());
        let deadline = Instant::now() + Duration::from_secs(2);
        while app.job.is_some() && Instant::now() < deadline {
            app.finish_job();
            std::thread::yield_now();
        }
        assert!(app.api.is_some());
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        frame(&mut app, &ctx, egui::Key::ArrowRight, egui::Modifiers::NONE);
        assert_eq!(app.state["cursor"], 3);
        frame(
            &mut app,
            &ctx,
            egui::Key::ArrowRight,
            egui::Modifiers::SHIFT,
        );
        assert_eq!(app.state["selected"], serde_json::json!([3, 2]));
        frame(&mut app, &ctx, egui::Key::Space, egui::Modifiers::NONE);
        assert_eq!(app.state["preview"], 2);
        app.run("preview".into(), &ctx);
        assert!(app.state["preview"].is_null());
        // A second tap requires release; holding Space must not flicker modes.
        let mut released = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Space,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        released.textures_delta.clear();
        frame(&mut app, &ctx, egui::Key::Space, egui::Modifiers::NONE);
        assert_eq!(app.state["preview"], 2);
        frame(&mut app, &ctx, egui::Key::ArrowRight, egui::Modifiers::NONE);
        assert_eq!(app.state["preview"], 1);
        frame(&mut app, &ctx, egui::Key::ArrowLeft, egui::Modifiers::NONE);
        assert_eq!(app.state["preview"], 2);
        frame(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
        assert!(app.state["preview"].is_null());
        frame(&mut app, &ctx, egui::Key::K, egui::Modifiers::CTRL);
        assert!(app.actions);
        app.action_query = "Поток".into();
        frame(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(!app.actions);
        assert_eq!(app.call(Command::Interaction)["view"], "list");
        // A paused idle frame must not re-query storage every old poll deadline.
        app.call(Command::IngestBytes {
            name: "external.png".into(),
            bytes: vec![42],
            source: "test".into(),
        });
        app.last_poll = Instant::now() - Duration::from_secs(1);
        frame(&mut app, &ctx, egui::Key::A, egui::Modifiers::NONE);
        assert_eq!(app.events.len(), 4);
        frame(&mut app, &ctx, egui::Key::F5, egui::Modifiers::NONE);
        assert_eq!(app.events.len(), 5);
        // Palette selection requests a reveal once, then stays still on idle frames.
        frame(&mut app, &ctx, egui::Key::K, egui::Modifiers::CTRL);
        frame(&mut app, &ctx, egui::Key::A, egui::Modifiers::NONE);
        assert!(!app.scroll_actions);
        frame(&mut app, &ctx, egui::Key::ArrowDown, egui::Modifiers::NONE);
        assert_eq!(app.action_selected, 1);
        assert!(!app.scroll_actions);
        frame(&mut app, &ctx, egui::Key::K, egui::Modifiers::CTRL);
        // Preview navigation selects its current item; restore a group for the
        // independent batch-delete scenario below.
        app.state = app.call(Command::Select {
            id: 3,
            mode: SelectionMode::Replace,
        });
        app.state = app.call(Command::Select {
            id: 2,
            mode: SelectionMode::Range,
        });
        frame(&mut app, &ctx, egui::Key::Delete, egui::Modifiers::NONE);
        assert_eq!(app.pending_delete, vec![3, 2]);
        assert_eq!(app.events.len(), 5);
        frame(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(app.pending_delete.is_empty());
        assert_eq!(app.events.len(), 3);
        app.call(Command::SetShortcut {
            id: "preview".into(),
            binding: Some("F6".into()),
            replace: false,
            reset: false,
        });
        frame(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(app.call(Command::Interaction)["preview"].is_null());
        frame(&mut app, &ctx, egui::Key::F6, egui::Modifiers::NONE);
        assert!(app.call(Command::Interaction)["preview"].is_i64());
        frame(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
        frame(&mut app, &ctx, egui::Key::K, egui::Modifiers::CTRL);
        frame(
            &mut app,
            &ctx,
            egui::Key::Comma,
            egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
        );
        assert!(app.shortcut_editor.is_some());
        assert_eq!(app.call(Command::Interaction)["settings_open"], false);
        app.shortcut_editor = None;
        let mut released = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Comma,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        released.textures_delta.clear();
        frame(&mut app, &ctx, egui::Key::Comma, egui::Modifiers::CTRL);
        assert_eq!(app.call(Command::Interaction)["settings_open"], true);

        // Production handoff: a worker prepares files, then the window-thread
        // hook calls the same dispatcher using a synthetic native boundary.
        struct FakeDrag(
            std::thread::ThreadId,
            std::sync::Arc<std::sync::atomic::AtomicUsize>,
        );
        impl katran::drag_out::Runner for FakeDrag {
            fn run(
                &mut self,
                paths: &[PathBuf],
                _: Option<&katran::drag_out::Preview>,
                owner: u64,
            ) -> Result<katran::drag_out::Outcome, String> {
                assert_eq!(std::thread::current().id(), self.0);
                assert_eq!(owner, 77);
                assert_eq!(paths.len(), 1);
                assert!(paths[0].is_file());
                self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(katran::drag_out::Outcome {
                    dropped: true,
                    warnings: vec![],
                })
            }
        }
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        app.api.as_mut().unwrap().set_drag_runner(Box::new(FakeDrag(
            std::thread::current().id(),
            calls.clone(),
        )));
        app.start_drag(vec![1], &ctx);
        let deadline = Instant::now() + Duration::from_secs(2);
        while app.job.is_some() && Instant::now() < deadline {
            app.finish_job();
            std::thread::yield_now();
        }
        assert!(app.api.is_some());
        assert!(app.native_drag.is_some());
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        let mut input = egui::RawInput::default();
        app.perform_native_drag(&ctx, &mut input);
        assert!(app.native_drag.is_none());
        assert!(app.api.is_some());
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(app.message.contains("завершено"));
        assert!(
            input
                .events
                .iter()
                .any(|e| matches!(e, egui::Event::PointerButton { pressed: false, .. }))
        );
    }
    #[test]
    fn physical_backslash_toggles_pods_catalogue_and_ctrl_opens_selector() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        app.state = app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Pods,
        });
        app.refresh();
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        let input = |ctrl| egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Slash,
                physical_key: Some(egui::Key::Backslash),
                pressed: true,
                repeat: false,
                modifiers: if ctrl {
                    egui::Modifiers::CTRL
                } else {
                    egui::Modifiers::NONE
                },
            }],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input(false), |ui| app.render(ui));
        output.textures_delta.clear();
        assert_eq!(app.state["emoji_catalogue"], true);
        assert_eq!(app.state["tab"], "pods");
        assert!(!app.tag_menu.open);
        assert!(!app.events.is_empty());
        let release = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Slash,
                physical_key: Some(egui::Key::Backslash),
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut output = ctx.run_ui(release, |ui| app.render(ui));
        output.textures_delta.clear();
        let mut output = ctx.run_ui(input(true), |ui| app.render(ui));
        output.textures_delta.clear();
        assert!(app.pods_ui.selector_open);
    }

    #[test]
    fn emoji_catalogue_ctrl_copy_adds_multiple_pods() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Pods,
        });
        app.state = app.call(Command::SetEmojiCatalogue { enabled: true });
        app.refresh();
        let ids: Vec<i64> = app
            .events
            .iter()
            .take(2)
            .map(|e| e["id"].as_i64().unwrap())
            .collect();
        app.call(Command::SetVisible { ids: ids.clone() });
        app.call(Command::Select {
            id: ids[0],
            mode: SelectionMode::Replace,
        });
        app.state = app.call(Command::Select {
            id: ids[1],
            mode: SelectionMode::Toggle,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        let input = egui::RawInput {
            events: vec![egui::Event::Copy],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.render(ui));
        output.textures_delta.clear();
        assert!(app.message.contains('2'), "{}", app.message);
        app.call(Command::SetEmojiCatalogue { enabled: false });
        let saved = app.call(Command::BrowseShelfSorted {
            query: String::new(),
            limit: 100,
            cursor: None,
        });
        assert_eq!(saved["events"].as_array().unwrap().len(), 2);
    }
    #[test]
    fn physical_backslash_does_not_leave_other_tabs_or_open_tags() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        for tab in [
            katran::interaction::ShelfTab::Images,
            katran::interaction::ShelfTab::Files,
        ] {
            app.state = app.call(Command::SetTab { tab });
            app.refresh();
            for ctrl in [false, true] {
                let ctx = egui::Context::default();
                ui_style::install(&ctx);
                let input = egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: egui::Key::Slash,
                        physical_key: Some(egui::Key::Backslash),
                        pressed: true,
                        repeat: false,
                        modifiers: if ctrl {
                            egui::Modifiers::CTRL
                        } else {
                            egui::Modifiers::NONE
                        },
                    }],
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| app.render(ui));
                output.textures_delta.clear();
                assert_eq!(app.state["tab"], serde_json::json!(tab));
                assert_ne!(app.state["emoji_catalogue"], true);
                assert!(!app.pods_ui.selector_open);
                assert!(!app.tag_menu.open);
            }
        }
    }
    #[test]
    fn emoji_category_picker_keyboard_filters_and_closes() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Pods,
        });
        app.state = app.call(Command::SetEmojiCatalogue { enabled: true });
        app.refresh();
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        let key = |pressed, mods| egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Slash,
                physical_key: Some(egui::Key::Backslash),
                pressed,
                repeat: false,
                modifiers: mods,
            }],
            ..Default::default()
        };
        let mut out = ctx.run_ui(key(true, egui::Modifiers::SHIFT), |ui| app.render(ui));
        out.textures_delta.clear();
        assert!(app.pods_ui.category_open);
        assert_eq!(app.state["emoji_catalogue"], true);
        assert!(
            ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new("emoji-category-button-rect")))
                .is_some()
        );
        let mut out = ctx.run_ui(key(false, egui::Modifiers::SHIFT), |ui| app.render(ui));
        out.textures_delta.clear();
        let mut out = ctx.run_ui(key(true, egui::Modifiers::SHIFT), |ui| app.render(ui));
        out.textures_delta.clear();
        assert!(!app.pods_ui.category_open);
        let mut out = ctx.run_ui(key(false, egui::Modifiers::SHIFT), |ui| app.render(ui));
        out.textures_delta.clear();
        let mut out = ctx.run_ui(key(true, egui::Modifiers::SHIFT), |ui| app.render(ui));
        out.textures_delta.clear();
        assert!(app.pods_ui.category_open);
        app.pods_ui.category_query = "animals".into();
        let mut out = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: Some(egui::Key::Enter),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        out.textures_delta.clear();
        assert!(!app.pods_ui.category_open);
        assert_eq!(app.state["emoji_category"], "Animals & Nature");
        assert!(
            app.events
                .iter()
                .all(|event| event["category"]["group"] == "Animals & Nature")
        );
        assert!(app.pods_ui.category_total.unwrap() > 100);
        let focused = ctx
            .memory(|memory| memory.focused())
            .expect("category search retains focus");
        assert!(egui::TextEdit::load_state(&ctx, focused).is_some());
        // The closed picker can leave its TextEdit focused until a later frame.
        // Rendering those frames must not reacquire the Context lock recursively.
        for _ in 0..3 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.render(ui));
            out.textures_delta.clear();
            assert!(!app.pods_ui.category_open);
            assert_eq!(app.state["emoji_category"], "Animals & Nature");
        }
    }
    #[test]
    fn emoji_category_shortcut_does_nothing_outside_catalogue() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        for tab in [
            katran::interaction::ShelfTab::Images,
            katran::interaction::ShelfTab::Pods,
        ] {
            app.state = app.call(Command::SetTab { tab });
            app.refresh();
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Slash,
                    physical_key: Some(egui::Key::Backslash),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::SHIFT,
                }],
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.render(ui));
            out.textures_delta.clear();
            assert!(!app.pods_ui.category_open);
            assert_eq!(app.state["tab"], serde_json::json!(tab));
        }
    }
    #[test]
    fn emoji_category_picker_supports_arrows_and_blocks_other_shortcuts() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Pods,
        });
        app.state = app.call(Command::SetEmojiCatalogue { enabled: true });
        app.refresh();
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        app.open_emoji_categories();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.render(ui));
        out.textures_delta.clear();
        frame(
            &mut app,
            &ctx,
            egui::Key::K,
            egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
        );
        assert!(!app.workspace.open);
        assert!(app.pods_ui.category_open);
        frame(&mut app, &ctx, egui::Key::ArrowDown, egui::Modifiers::NONE);
        assert_eq!(app.pods_ui.category_selected, 1);
        frame(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(!app.pods_ui.category_open);
        assert_eq!(app.state["emoji_category"], "Smileys & Emotion");
        app.open_emoji_categories();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.render(ui));
        out.textures_delta.clear();
        frame(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(app.state["emoji_category"].is_null());
        assert_eq!(app.pods_ui.category_total, Some(3781));
        app.open_emoji_categories();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.render(ui));
        out.textures_delta.clear();
        for selected in 1..=9 {
            frame(&mut app, &ctx, egui::Key::ArrowDown, egui::Modifiers::NONE);
            assert_eq!(app.pods_ui.category_selected, selected);
            assert!(app.pods_ui.category_open);
        }
        frame(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(app.state["emoji_category"], "Flags");
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.render(ui));
        out.textures_delta.clear();
    }
    #[test]
    fn emoji_category_picker_mouse_selects_a_group() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Pods,
        });
        app.state = app.call(Command::SetEmojiCatalogue { enabled: true });
        app.refresh();
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        app.open_emoji_categories();
        for _ in 0..3 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(940.0, 680.0),
                    )),
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            out.textures_delta.clear();
        }
        let button = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("emoji-category-button-rect")))
            .unwrap();
        let popup = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("emoji-category-popup-rect")))
            .unwrap();
        assert!(popup.top() >= button.bottom(), "{popup:?} / {button:?}");
        let row = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new(("emoji-category-row", 1usize))))
            .unwrap();
        let pos = row.center();
        for pressed in [true, false] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(940.0, 680.0),
                )),
                events: vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.render(ui));
            out.textures_delta.clear();
        }
        assert!(!app.pods_ui.category_open);
        assert_eq!(app.state["emoji_category"], "Smileys & Emotion");
    }
    #[test]
    fn emoji_category_load_more_preserves_filter_and_selection() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Pods,
        });
        app.call(Command::SetEmojiCatalogue { enabled: true });
        app.state = app.call(Command::SetEmojiCategory {
            group: Some("People & Body".into()),
        });
        app.events.clear();
        app.refresh();
        assert_eq!(app.events.len(), 1000);
        assert_eq!(app.pods_ui.category_total, Some(2261));
        let selected = app.events[0]["id"].as_i64().unwrap();
        app.call(Command::SetVisible {
            ids: vec![selected],
        });
        app.state = app.call(Command::Select {
            id: selected,
            mode: SelectionMode::Replace,
        });
        app.load_more();
        assert_eq!(app.events.len(), 2000);
        app.load_more();
        assert_eq!(app.events.len(), 2261);
        assert!(app.next_cursor.is_none());
        assert!(
            app.events
                .iter()
                .all(|e| e["category"]["group"] == "People & Body")
        );
        assert_eq!(app.call(Command::Interaction)["selected"][0], selected);
    }
    #[test]
    fn emoji_category_button_toggles_popup_by_mouse() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Pods,
        });
        app.state = app.call(Command::SetEmojiCatalogue { enabled: true });
        app.refresh();
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(940.0, 680.0));
        for _ in 0..2 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            out.textures_delta.clear();
        }
        let button = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("emoji-category-button-rect")))
            .unwrap();
        let pos = button.center();
        for cycle in 0..2 {
            for pressed in [true, false] {
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    events: vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| app.render(ui));
                out.textures_delta.clear();
            }
            assert_eq!(app.pods_ui.category_open, cycle == 0, "click cycle {cycle}");
        }
    }
    #[test]
    fn emoji_category_picker_escape_closes_without_hiding_shelf() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Pods,
        });
        app.state = app.call(Command::SetEmojiCatalogue { enabled: true });
        app.refresh();
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        app.open_emoji_categories();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.render(ui));
        out.textures_delta.clear();
        frame(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
        assert!(!app.pods_ui.category_open);
        assert_eq!(app.state["emoji_catalogue"], true);
    }
    #[test]
    fn emoji_mode_bar_sits_below_tabs_and_search_stays_full_width() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        app.state = app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Pods,
        });
        app.refresh();
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(940.0, 680.0));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        assert!(
            ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new("test-emoji-mode-bar-rect")))
                .is_none()
        );
        app.state = app.call(Command::SetEmojiCatalogue { enabled: true });
        app.refresh();
        for _ in 0..2 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            output.textures_delta.clear();
        }
        let bar = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("test-emoji-mode-bar-rect")))
            .unwrap();
        let tabs = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("test-tabs-rect")))
            .unwrap();
        let search = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("test-search-rect")))
            .unwrap();
        let left = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("test-emoji-load-more-rect")))
            .unwrap();
        let right = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("emoji-category-button-rect")))
            .unwrap();
        assert!(
            bar.top() >= tabs.bottom() - 1.0,
            "bar={bar:?}, tabs={tabs:?}"
        );
        assert!(
            left.right() < right.left(),
            "left={left:?}, right={right:?}"
        );
        assert!(
            left.left() - bar.left() < 20.0 && bar.right() - right.right() < 20.0,
            "bar={bar:?}, left={left:?}, right={right:?}"
        );
        assert!(
            search.width() > bar.width() * 0.9,
            "search={search:?}, bar={bar:?}"
        );
        app.state = app.call(Command::SetEmojiCatalogue { enabled: false });
        app.refresh();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        assert!(
            ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new("test-emoji-mode-bar-rect")))
                .is_none()
        );
    }
    #[test]
    fn emoji_mode_bar_load_more_responds_to_mouse() {
        let root = tempfile::tempdir().unwrap();
        let mut app = test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Pods,
        });
        app.state = app.call(Command::SetEmojiCatalogue { enabled: true });
        app.refresh();
        let ctx = egui::Context::default();
        ui_style::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(940.0, 680.0));
        for _ in 0..2 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            output.textures_delta.clear();
        }
        assert_eq!(app.events.len(), 1000);
        let pos = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("test-emoji-load-more-rect")))
            .unwrap()
            .center();
        for pressed in [true, false] {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events: vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.render(ui));
            output.textures_delta.clear();
        }
        assert_eq!(app.events.len(), 2000);
    }
}
