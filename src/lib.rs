use rusqlite::{Connection, OptionalExtension, params};
mod ai_component_bundle;
pub mod ai_components;
mod audio_extract;
mod bs_collection;
pub mod capture;
pub mod capture_events;
mod catalogue_query;
mod catalogue_schema;
mod catalogue_snapshot;
mod classification_runtime;
pub mod clipboard_files;
pub mod clipboard_listener;
mod collection;
mod collection_kind;
mod collection_rename;
pub mod compact_layout;
pub mod copy_out;
mod delete_jobs;
mod delete_selection;
pub mod delete_shelf;
pub mod density;
pub mod diagnostics;
pub mod domain_jobs;
pub mod downloads;
pub mod drag_out;
mod drag_session;
pub mod everything;
mod favicon_fetch;
pub mod file_types;
pub mod file_visual;
mod files_pointer;
mod files_service;
mod files_store;
mod folder_bundle_service;
mod folder_collection;
mod folder_commit;
mod folder_cpu_runtime;
mod folder_delete;
mod folder_gpu_runtime;
mod folder_import;
pub mod folder_launch;
pub mod folder_search_rank;
pub mod folder_semantic;
mod folder_shortcuts;
pub mod folder_transfer;
pub mod folder_watch;
mod foreground_windows;
mod google_lens;
mod image_collection;
mod image_translate;
mod image_translation_batch;
mod image_upscale;
pub mod interaction;
mod jobs_service;
pub mod known_folders;
pub mod link_fragments;
mod link_visual;
pub mod markdown;
mod media_capture;
pub mod media_playback;
#[cfg(windows)]
pub mod media_playback_mpv;
pub mod media_runtime;
mod media_service;
pub mod notion;
pub mod notion_reader;
pub mod notion_rich;
pub mod open_file;
pub mod origin;
pub mod pages;
mod paste_service;
pub mod pinned;
mod pinned_open;
pub mod pinned_order;
pub mod safe_recycle;
pub mod screenshot_identity;
mod search_history;
pub mod settings;
pub mod sharex;
mod shelf_tabs;
pub mod shell_visual_worker;
pub mod shortcuts;
pub mod sorting;
pub mod source_policy;
pub mod source_runtime;
mod source_service;
pub mod tab_layout;
pub mod tab_service;
pub mod table_clipboard;
pub mod table_fragments;
mod table_service;
mod tag_service;
pub mod tag_slots;
pub mod text_fragments;
mod text_service;
mod text_vault;
mod transfer_service;
mod translate_components;
mod upscale_components;
pub mod work_folder;
mod workspace_service;
use interaction::Interaction;
use std::{
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub mod actions;
pub mod api;
pub mod app_handlers;
mod app_picker;
pub mod preview;
pub mod preview_snapshot;
pub mod preview_view;
pub mod quicklook;
pub mod quicklook_backend;
pub mod quicklook_process;
pub mod quicklook_transport;
pub mod storage;
pub mod table_view;
pub mod updater;
pub use api::*;
mod desktop_assets;
mod desktop_pins;
mod desktop_projection;
mod desktop_selection;
pub mod desktop_wallpaper;
pub mod emoji_ai;
pub mod emoji_fonts;
pub mod emoji_render;
pub mod overlay;
mod overlay_service;
pub mod overlay_windows;
mod pod_metadata;
pub mod pods;
pub mod theme;
pub mod theme_backgrounds;
mod theme_service;
pub mod tray;
pub mod video_backgrounds;
pub mod wallpaper_engine;

/// The only action dispatcher. Transports and future UI call this contract.
pub struct Service {
    media: media_service::MediaState,
    known_folder_provider: Box<dyn known_folders::Provider>,
    emoji_ai: std::sync::Arc<std::sync::Mutex<Box<dyn emoji_ai::Backend>>>,
    ai_components: ai_components::Manager,
    emoji_ai_backend_injected: bool,
    folder_semantic: std::sync::Arc<std::sync::Mutex<Box<dyn folder_semantic::Backend>>>,
    folder_semantic_source: std::sync::Arc<std::sync::Mutex<Box<dyn folder_semantic::Source>>>,
    folder_semantic_session: String,
    window_visible: bool,
    overlay_session: overlay::Session,
    overlay_host: Box<dyn overlay::Host + Send>,
    overlay_copy: Option<crate::overlay_service::PendingPaste>,
    clipboard_files: Box<dyn clipboard_files::Source>,
    transfer_sequence: Option<u32>,
    transfer_intent: Option<(Vec<SelectionRef>, bool)>,
    work_folder: work_folder::State,
    pages: std::cell::RefCell<work_folder::State>,
    updater: updater::Updater,
    checked_update: Option<updater::Release>,
    update_status: serde_json::Value,
    app_provider: std::sync::Arc<std::sync::Mutex<Box<dyn app_handlers::Provider>>>,
    app_sessions: app_picker::Sessions,
    table_clipboard: std::sync::Arc<std::sync::Mutex<Box<dyn table_clipboard::Sink>>>,
    text_clipboard: std::sync::Arc<std::sync::Mutex<Box<dyn text_fragments::ClipboardSink>>>,
    trash: std::sync::Arc<std::sync::Mutex<Box<dyn downloads::Trash>>>,
    jobs: domain_jobs::DomainJobs<jobs_service::PreparedWork>,
    image_translation: std::sync::Arc<std::sync::Mutex<image_translate::Session>>,
    classification: classification_runtime::ClassificationRuntime,
    source_runtime: source_runtime::SourceRuntime,
    source_configured: bool,
    source_runtime_started: bool,
    external_preview: std::sync::Arc<std::sync::Mutex<Box<dyn quicklook::Launcher>>>,
    file_launcher: std::sync::Arc<std::sync::Mutex<Box<dyn open_file::Launcher>>>,
    sharex_scanner: sharex::SharexScanner,
    downloads_scanner: downloads::DownloadsScanner,
    capture_events: capture_events::Schedule,
    capture_clock: Box<dyn capture_events::Clock>,
    capture_source: Option<Box<dyn capture_events::Source>>,
    pending_drag: Option<drag_session::Prepared>,
    drag_runner: Box<dyn drag_out::Runner>,
    diagnostics: Option<diagnostics::Logger>,
    db: Connection,
    root: PathBuf,
    quota: u64,
    capture_enabled: bool,
    clipboard_sequence: u32,
    recent_clipboard_image: Option<capture::RecentClipboardImage>,
    pages_delete_confirmation: Option<Vec<SelectionRef>>,
    owned_table_tokens: std::collections::VecDeque<String>,
    interaction: Interaction,
    settings: settings::Settings,
    shortcuts: shortcuts::Shortcuts,
    ingest_origin: origin::Origin,
    read_only: bool,
}
impl Service {
    pub fn set_known_folder_provider(&mut self, provider: Box<dyn known_folders::Provider>) {
        self.known_folder_provider = provider;
    }
    pub fn set_updater(&mut self, updater: updater::Updater) {
        self.updater = updater;
        self.checked_update = None;
        self.update_status =
            serde_json::json!({"state":"not_checked","current_version":env!("CARGO_PKG_VERSION")});
    }
    /// Inject a search backend, including synthetic backends for API testing.
    pub fn set_emoji_ai_backend(&mut self, backend: Box<dyn emoji_ai::Backend>) {
        self.emoji_ai = std::sync::Arc::new(std::sync::Mutex::new(backend));
        self.emoji_ai_backend_injected = true;
    }
    pub fn set_folder_semantic_backend(
        &mut self,
        backend: Box<dyn folder_semantic::Backend>,
        source: Box<dyn folder_semantic::Source>,
    ) {
        self.folder_semantic = std::sync::Arc::new(std::sync::Mutex::new(backend));
        self.folder_semantic_source = std::sync::Arc::new(std::sync::Mutex::new(source));
    }
    fn accept_update_check(&mut self, status: updater::UpdateStatus) -> Result<serde_json::Value> {
        self.checked_update = status.release.clone();
        self.update_status =
            serde_json::to_value(status).map_err(|error| ApiError::new("update_error", error))?;
        Ok(self.update_status.clone())
    }
    fn accept_update_install(
        &mut self,
        installed: updater::InstalledUpdate,
    ) -> Result<serde_json::Value> {
        self.checked_update = None;
        self.update_status = serde_json::json!({"state":"installed","current_version":env!("CARGO_PKG_VERSION"),"installed":installed});
        Ok(self.update_status.clone())
    }
    pub fn set_table_clipboard_sink(&mut self, sink: Box<dyn table_clipboard::Sink>) {
        self.table_clipboard = std::sync::Arc::new(std::sync::Mutex::new(sink));
    }
    pub fn set_text_clipboard_sink(&mut self, sink: Box<dyn text_fragments::ClipboardSink>) {
        self.text_clipboard = std::sync::Arc::new(std::sync::Mutex::new(sink));
    }
    pub fn set_app_provider(&mut self, provider: Box<dyn app_handlers::Provider>) {
        self.app_provider = std::sync::Arc::new(std::sync::Mutex::new(provider));
        self.app_sessions = Default::default();
    }
    /// Injectable external-preview boundary for synthetic tests and embedded clients.
    pub fn set_preview_launcher(&mut self, launcher: Box<dyn quicklook::Launcher>) {
        self.external_preview = std::sync::Arc::new(std::sync::Mutex::new(launcher));
    }
    pub fn set_file_launcher(&mut self, launcher: Box<dyn open_file::Launcher>) {
        self.file_launcher = std::sync::Arc::new(std::sync::Mutex::new(launcher));
    }
    pub fn set_trash(&mut self, trash: Box<dyn downloads::Trash>) {
        self.trash = std::sync::Arc::new(std::sync::Mutex::new(trash));
    }

    pub fn attach_logger(&mut self, logger: diagnostics::Logger) {
        self.diagnostics = Some(logger);
    }
    pub fn logger(&self) -> Option<diagnostics::Logger> {
        self.diagnostics.clone()
    }
    pub fn open(root: &Path, quota: u64) -> Result<Self> {
        fs::create_dir_all(root.join("blobs"))?;
        let root = fs::canonicalize(root)?;
        let db = Connection::open(root.join("index.sqlite3"))?;
        catalogue_schema::check_version(&db)?;
        catalogue_schema::backup_before_migration(&db, &root)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS blobs(hash TEXT PRIMARY KEY, size INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS events(
              id INTEGER PRIMARY KEY, detected_at_ms INTEGER NOT NULL, source TEXT NOT NULL,
              name TEXT NOT NULL, path TEXT NOT NULL, size INTEGER NOT NULL,
              blob_hash TEXT REFERENCES blobs(hash));",
        )?;
        let has_origin: bool = db.query_row(
            "SELECT COUNT(*)>0 FROM pragma_table_info('events') WHERE name='origin_json'",
            [],
            |r| r.get(0),
        )?;
        if !has_origin {
            db.execute_batch(
                "ALTER TABLE events ADD COLUMN origin_json TEXT NOT NULL DEFAULT '{}';",
            )?;
        }
        storage::initialize(&db, &root)?;
        catalogue_schema::migrate(&db)?;
        pages::ensure_pins(&db)?;
        classification_runtime::recover_startup(&db)?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS preferences (key TEXT PRIMARY KEY, document TEXT NOT NULL);")?;
        let (mut settings, migrate_preferences) =
            settings::read_profile(&db, || settings::Settings::defaults(quota))?;
        settings.hide_excess_numbered_tabs();
        settings
            .validate(0)
            .map_err(|e| ApiError::new("settings_error", e))?;
        settings.materialize_tab_preferences();
        if migrate_preferences {
            settings::write_profile(&db, &settings)?;
        }
        let mut interaction = Interaction::default();
        if !settings.tab_enabled(interaction.tab) {
            interaction.tab = interaction::ShelfTab::All;
        }
        interaction.last_tab = settings
            .visible_tabs()
            .first()
            .copied()
            .unwrap_or(interaction::ShelfTab::All);
        interaction.apply_tab_preferences(&settings);
        let shortcuts =
            shortcuts::Shortcuts::load(&root).map_err(|e| ApiError::new(&e.code, e.message))?;
        Ok(Self {
            known_folder_provider: Box::new(known_folders::NativeProvider),
            ai_components: Default::default(),
            emoji_ai: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                emoji_ai::Resident::new(root.clone()),
            ))),
            emoji_ai_backend_injected: false,
            folder_semantic: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                folder_semantic::Resident::new(root.clone()),
            ))),
            folder_semantic_source: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                folder_semantic::EverythingSource,
            ))),
            folder_semantic_session: folder_semantic::new_session(),
            media: media_service::MediaState::new(false),
            window_visible: true,
            overlay_session: Default::default(),
            overlay_host: Box::new(overlay_windows::WindowsHost::new()),
            overlay_copy: None,
            clipboard_files: Box::new(clipboard_files::Native),
            transfer_sequence: None,
            transfer_intent: None,
            work_folder: Default::default(),
            pages: std::cell::RefCell::new(work_folder::State::pages()),
            updater: updater::Updater::native(env!("CARGO_PKG_VERSION"))?,
            checked_update: None,
            update_status: serde_json::json!({"state":"not_checked","current_version":env!("CARGO_PKG_VERSION")}),
            app_provider: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                app_handlers::NativeProvider,
            ))),
            app_sessions: Default::default(),
            table_clipboard: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                table_clipboard::NativeClipboard,
            ))),
            text_clipboard: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                text_fragments::NativeClipboard,
            ))),
            trash: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                downloads::RecycleOnlyTrash,
            ))),
            jobs: Default::default(),
            image_translation: Default::default(),
            classification: Default::default(),
            source_runtime: Default::default(),
            source_configured: false,
            source_runtime_started: false,
            external_preview: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                quicklook::NativeLauncher,
            ))),
            file_launcher: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                open_file::NativeLauncher,
            ))),
            sharex_scanner: Default::default(),
            downloads_scanner: Default::default(),
            capture_events: Default::default(),
            capture_clock: Box::new(capture_events::SystemClock::default()),
            capture_source: None,
            pending_drag: None,
            drag_runner: Box::new(drag_out::NativeRunner),
            diagnostics: None,
            db,
            root,
            quota: settings.quota_bytes,
            capture_enabled: settings.capture_on_start,
            clipboard_sequence: 0,
            recent_clipboard_image: None,
            pages_delete_confirmation: None,
            owned_table_tokens: Default::default(),
            interaction,
            settings,
            shortcuts,
            ingest_origin: origin::Origin::default(),
            read_only: false,
        })
    }

    pub fn open_read_only(root: &Path) -> Result<Self> {
        let root = fs::canonicalize(root)?;
        let db = Connection::open_with_flags(
            root.join("index.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        storage::register_sql(&db)?;
        let (mut settings, _) = settings::read_profile(&db, settings::Settings::default)?;
        settings.hide_excess_numbered_tabs();
        settings
            .validate(0)
            .map_err(|error| ApiError::new("settings_error", error))?;
        Ok(Self {
            known_folder_provider: Box::new(known_folders::NativeProvider),
            ai_components: Default::default(),
            emoji_ai: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                emoji_ai::Resident::new(root.clone()),
            ))),
            emoji_ai_backend_injected: false,
            folder_semantic: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                folder_semantic::Resident::new(root.clone()),
            ))),
            folder_semantic_source: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                folder_semantic::EverythingSource,
            ))),
            folder_semantic_session: folder_semantic::new_session(),
            media: media_service::MediaState::new(true),
            window_visible: true,
            overlay_session: Default::default(),
            overlay_host: Box::new(overlay_windows::WindowsHost::new()),
            overlay_copy: None,
            clipboard_files: Box::new(clipboard_files::Native),
            transfer_sequence: None,
            transfer_intent: None,
            work_folder: Default::default(),
            pages: std::cell::RefCell::new(work_folder::State::pages()),
            updater: updater::Updater::native(env!("CARGO_PKG_VERSION"))?,
            checked_update: None,
            update_status: serde_json::json!({"state":"not_checked","current_version":env!("CARGO_PKG_VERSION")}),
            app_provider: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                app_handlers::NativeProvider,
            ))),
            app_sessions: Default::default(),
            table_clipboard: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                table_clipboard::NativeClipboard,
            ))),
            text_clipboard: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                text_fragments::NativeClipboard,
            ))),
            trash: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                downloads::RecycleOnlyTrash,
            ))),
            jobs: Default::default(),
            image_translation: Default::default(),
            classification: Default::default(),
            source_runtime: Default::default(),
            source_configured: false,
            source_runtime_started: false,
            external_preview: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                quicklook::NativeLauncher,
            ))),
            file_launcher: std::sync::Arc::new(std::sync::Mutex::new(Box::new(
                open_file::NativeLauncher,
            ))),
            sharex_scanner: Default::default(),
            downloads_scanner: Default::default(),
            capture_events: Default::default(),
            capture_clock: Box::new(capture_events::SystemClock::default()),
            capture_source: None,
            pending_drag: None,
            drag_runner: Box::new(drag_out::NativeRunner),
            diagnostics: None,
            db,
            root,
            quota: settings.quota_bytes,
            capture_enabled: false,
            clipboard_sequence: 0,
            recent_clipboard_image: None,
            pages_delete_confirmation: None,
            owned_table_tokens: Default::default(),
            interaction: Interaction::default(),
            settings,
            shortcuts: shortcuts::Shortcuts::default(),
            ingest_origin: origin::Origin::default(),
            read_only: true,
        })
    }
    pub fn execute(&mut self, request: Request) -> serde_json::Value {
        let started = std::time::Instant::now();
        let hot = diagnostics::hot_command(&request.command);
        if hot.is_none()
            && let Some(log) = &self.diagnostics
        {
            log.record("command",serde_json::json!({"request_id":request.request_id,"command":diagnostics::summarize_command(&request.command),"cursor":self.interaction.cursor,"selected_count":self.interaction.selected.len(),"selected_sample":self.interaction.selected.iter().take(32).collect::<Vec<_>>()}));
        }
        self.reconcile_media();
        let result = if request.api_version != API_VERSION {
            Err(ApiError::new(
                "unsupported_version",
                "Expected api_version 1",
            ))
        } else {
            self.dispatch(request.command)
        };
        self.reconcile_media();
        if (hot.is_none()
            || result.is_err()
            || started.elapsed() >= std::time::Duration::from_millis(10))
            && let Some(log) = &self.diagnostics
        {
            log.record("result",match &result{Ok(value)=>serde_json::json!({"request_id":request.request_id,"ok":true,"elapsed_us":started.elapsed().as_micros(),"id":value.get("id"),"copied":value.get("copied"),"deleted":value.get("deleted"),"captured":value.get("captured")}),Err(error)=>serde_json::json!({"request_id":request.request_id,"ok":false,"elapsed_us":started.elapsed().as_micros(),"error":error})});
        }
        match result {
            Ok(value) => {
                serde_json::json!({"api_version":API_VERSION,"request_id":request.request_id,"ok":true,"result":value})
            }
            Err(error) => {
                serde_json::json!({"api_version":API_VERSION,"request_id":request.request_id,"ok":false,"error":error})
            }
        }
    }

    fn usage(&self) -> Result<u64> {
        Ok(self
            .db
            .query_row("SELECT COALESCE(SUM(size),0) FROM blobs", [], |r| r.get(0))?)
    }
    fn dispatch(&mut self, command: Command) -> Result<serde_json::Value> {
        if self.read_only
            && !matches!(
                command,
                Command::GetUpdateStatus
                    | Command::BrowseTabSnapshot { .. }
                    | Command::CatalogueStamp
                    | Command::Get { .. }
                    | Command::PreviewImage { .. }
                    | Command::PreviewFile { .. }
                    | Command::GetText { .. }
                    | Command::GetLink { .. }
                    | Command::GetLinkVisual { .. }
                    | Command::RefreshLinkVisual { .. }
                    | Command::ListDesktopAssets
                    | Command::ListLinkIds { .. }
                    | Command::GetTable { .. }
                    | Command::GetDocumentText { .. }
                    | Command::PreviewPath { .. }
                    | Command::ReadDocumentPath { .. }
            )
        {
            return Err(ApiError::new(
                "read_only",
                "Preview client cannot mutate state",
            ));
        }
        match command {
            Command::OpenMedia { id, revision } => self.open_media(id, revision),
            command @ Command::OpenCollectionMedia { .. } => self.begin_job(command),
            Command::ControlMedia { session, action } => self.control_media(session, action),
            Command::MediaState => self.media_state(),
            Command::CaptureMediaFrame { session } => self.capture_media_frame(session),
            command @ Command::ExtractVideoAudio { .. } => self.begin_job(command),
            command @ Command::UpscaleSelectedImage { .. } => self.begin_job(command),
            command @ Command::SearchSelectedImageWithGoogleLens => self.begin_job(command),
            command @ Command::CreateImageCollection => self.begin_job(command),
            command @ Command::CreateBsCollection => self.begin_job(command),
            command @ (Command::TranslateSelectedImage
            | Command::TranslateSelectedImageFrom { .. }) => self.begin_job(command),
            command @ Command::TranslationCollectionPage { .. } => self.begin_job(command),
            command @ Command::RenameCollectionLink { .. } => self.begin_job(command),
            Command::CollectionRenameInfo { id } => self.collection_rename_info(id),
            command @ Command::RenameCollection { .. } => self.begin_job(command),
            command @ Command::CopyCollectionPage { .. } => self.begin_job(command),
            command @ Command::OpenCollectionLink { .. } => self.begin_job(command),
            command @ Command::OpenBsEntry { .. } => self.begin_job(command),
            Command::ToggleMediaPause { session } => self.toggle_media_pause(session),
            Command::MediaFrame {
                session,
                after_serial,
            } => self.media_frame(session, after_serial),
            Command::AiComponentsStatus => {
                let mut status = self.ai_components.status(&self.root)?;
                let models = [
                    UpscaleOperation::RemacriX4,
                    UpscaleOperation::RealEsrganX2,
                    UpscaleOperation::RealEsrganX4,
                ]
                .into_iter()
                .map(|operation| {
                    let filename = operation.weights();
                    let found = upscale_components::discover(&self.root, filename)?;
                    Ok(serde_json::json!({"filename": filename, "found": found.model.is_some()}))
                })
                .collect::<Result<Vec<_>>>()?;
                status["image_upscale"] = serde_json::json!({
                    "runtime_found": upscale_components::resolve_python(&self.root).is_some(),
                    "models": models,
                });
                let translation =
                    translate_components::discover(&self.root, translate_components::MODEL);
                let mut sources = serde_json::Map::new();
                for source in [
                    ImageTranslationSource::Japanese,
                    ImageTranslationSource::Chinese,
                    ImageTranslationSource::TraditionalChinese,
                    ImageTranslationSource::Korean,
                ] {
                    let availability = match &translation {
                        Ok(status) => status.resolve(source).err().map(|error| error.message),
                        Err(error) => Some(error.message.clone()),
                    };
                    sources.insert(
                        source.code().into(),
                        serde_json::json!({
                            "ready": availability.is_none(), "message": availability,
                        }),
                    );
                }
                status["image_translate"] = serde_json::json!({
                    "ready": sources["ja"]["ready"],
                    "model": translate_components::MODEL,
                    "recognizes": ["ja", "zh", "zh-hant", "ko"],
                    "error": sources["ja"]["message"],
                    "sources": sources,
                });
                Ok(status)
            }
            Command::LaunchAiComponent { component, action } => {
                self.ai_components.launch(&self.root, component, action)
            }
            Command::MediaRuntimeStatus => Ok(media_runtime::status()),
            Command::EnsureMediaRuntime => {
                media_runtime::install().map_err(|e| ApiError::new("media_runtime_error", e))
            }
            Command::RestartApplication => Ok(serde_json::json!({"restart_requested":true})),
            Command::VideoBackgrounds => video_backgrounds::catalogue(&self.root)
                .map(|items| serde_json::json!({"items":items}))
                .map_err(|e| ApiError::new("video_background_error", e)),
            Command::GetVideoBackground { id } => video_backgrounds::get(&self.root, &id)
                .map_err(|e| ApiError::new("video_background_error", e)),
            Command::ImportVideoBackground { path } => {
                let prepared = video_backgrounds::prepare(&path)
                    .map_err(|e| ApiError::new("video_background_error", e))?;
                video_backgrounds::commit(&self.root, prepared)
                    .map_err(|e| ApiError::new("video_background_error", e))
            }
            Command::UseSelectedVideoAsBackground => {
                let event = self.selected_background_video()?;
                let prepared = video_backgrounds::prepare_event(&event)
                    .map_err(|e| ApiError::new("video_background_error", e))?;
                self.validate_job_events(&[event])?;
                let result = video_backgrounds::commit(&self.root, prepared)
                    .map_err(|e| ApiError::new("video_background_error", e))?;
                self.activate_video_background(result)
            }
            Command::UseSelectedVideoAsDesktopWallpaper
            | Command::UseSelectedVideoAsSilentDesktopWallpaper => {
                let silent = matches!(command, Command::UseSelectedVideoAsSilentDesktopWallpaper);
                let event = self.selected_background_video()?;
                let path = if silent {
                    wallpaper_engine::stage_silent(&self.root, &event)?
                } else {
                    wallpaper_engine::stage(&self.root, &event)?
                };
                self.validate_job_events(std::slice::from_ref(&event))?;
                wallpaper_engine::handoff(&self.root, &path, &event.path, silent)
            }
            Command::UseSelectedImageAsBackground => {
                let event = self.selected_background_image()?;
                let prepared = theme_backgrounds::prepare_event(&event)?;
                let result = theme_backgrounds::commit(&self.root, prepared)?;
                self.activate_background(result)
            }
            Command::UseSelectedImageAsDesktopWallpaper => {
                let event = self.selected_background_image()?;
                let prepared = theme_backgrounds::prepare_event(&event)?;
                self.validate_job_events(&[event])?;
                let result = theme_backgrounds::commit(&self.root, prepared)?;
                let path = result["path"].as_str().ok_or_else(|| {
                    ApiError::new("wallpaper_error", "Managed wallpaper path is missing")
                })?;
                desktop_wallpaper::set_wallpaper(
                    std::path::Path::new(path),
                    &desktop_wallpaper::NativeWallpaperHost,
                )
                .map_err(|e| ApiError::new("wallpaper_error", e))?;
                self.record_desktop_wallpaper(result["id"].as_str().unwrap_or(""))?;
                Ok(serde_json::json!({"desktop_wallpaper_applied": true, "background": result}))
            }
            Command::ListDesktopAssets => desktop_assets::list_available(
                &self.root,
                &self.settings.theme,
                self.settings.desktop_wallpaper_id.as_deref(),
            ),
            Command::DeleteDesktopAsset { id } => {
                let event_id = desktop_projection::id_for_typed(&id);
                if desktop_pins::rank(&self.db, event_id)?.is_some() {
                    return Err(ApiError::new(
                        "pinned",
                        "Unpin this Desktop asset before deleting it",
                    ));
                }
                let wallpapers = if id.starts_with("image:") {
                    desktop_wallpaper::current_wallpapers().unwrap_or_default()
                } else {
                    Vec::new()
                };
                let result = desktop_assets::delete(
                    &self.root,
                    &id,
                    &self.settings.theme,
                    self.settings.desktop_wallpaper_id.as_deref(),
                    &wallpapers,
                )?;
                desktop_pins::remove(&self.db, event_id)?;
                Ok(result)
            }
            Command::ApplyDesktopAsset { id, target } => {
                let asset = desktop_assets::lookup(&self.root, &id)?;
                let kind = asset["kind"].as_str().unwrap_or("");
                let raw_id = id.split_once(':').map(|(_, raw)| raw).unwrap_or("");
                match (kind, target.as_str()) {
                    ("image", "katran") => {
                        self.activate_background(theme_backgrounds::get(&self.root, raw_id)?)
                    }
                    ("video", "katran") => self.activate_video_background(
                        video_backgrounds::get(&self.root, raw_id)
                            .map_err(|e| ApiError::new("invalid_video", e))?,
                    ),
                    ("image", "windows") => {
                        let path = asset["path"].as_str().ok_or_else(|| {
                            ApiError::new("invalid_background", "Missing managed image path")
                        })?;
                        desktop_wallpaper::set_wallpaper(
                            std::path::Path::new(path),
                            &desktop_wallpaper::NativeWallpaperHost,
                        )
                        .map_err(|e| ApiError::new("wallpaper_error", e))?;
                        self.record_desktop_wallpaper(raw_id)?;
                        Ok(serde_json::json!({"desktop_wallpaper_applied":true,"background":asset}))
                    }
                    _ => Err(ApiError::new(
                        "invalid_target",
                        "Unsupported background target for this asset",
                    )),
                }
            }
            Command::ImportThemeBackground { path } => theme_backgrounds::import(&self.root, &path),
            Command::ListThemeBackgrounds => theme_backgrounds::list(&self.root),
            Command::GetThemeBackground { id } => theme_backgrounds::get(&self.root, &id),
            Command::Themes => Ok(theme::catalogue(&self.settings.theme)),
            Command::SetTheme { theme } => {
                let mut settings = self.settings.clone();
                settings.theme = theme;
                self.dispatch(Command::SetSettings { settings })?;
                Ok(theme::catalogue(&self.settings.theme))
            }
            Command::WindowVisibility => Ok(serde_json::json!({"visible":self.window_visible})),
            Command::SetWindowVisibility { visible } => {
                self.window_visible = visible;
                if !visible {
                    self.interaction.settings_open = false;
                }
                Ok(serde_json::json!({"visible":visible}))
            }
            Command::ToggleWindowVisibility => {
                self.window_visible = !self.window_visible;
                if !self.window_visible {
                    self.interaction.settings_open = false;
                }
                Ok(serde_json::json!({"visible":self.window_visible}))
            }
            Command::ToggleResidentOverlay {
                owner_window,
                capture,
            } => self.toggle_resident_overlay(owner_window, capture),
            Command::EmojiCategories => {
                Ok(serde_json::json!({"groups":pod_metadata::emoji_groups()}))
            }
            Command::EmojiAiStatus if self.emoji_ai_backend_injected => {
                Ok(serde_json::json!({"available":true}))
            }
            Command::EmojiAiStatus => emoji_ai::status(&self.root),
            Command::SearchEmojiAi {
                query,
                offset,
                limit,
            } => {
                if self.interaction.tab != interaction::ShelfTab::Pods
                    || !self.interaction.emoji_catalogue
                {
                    return Err(ApiError::new("invalid_tab", "Emoji catalogue is not open"));
                }
                let mut backend = self.emoji_ai.lock().map_err(|_| {
                    ApiError::new(
                        "emoji_ai_unavailable",
                        "Local emoji AI backend is unavailable",
                    )
                })?;
                emoji_ai::search(&mut **backend, &query, offset, limit)
            }
            Command::SetEmojiCategory { group } => {
                if self.interaction.tab != interaction::ShelfTab::Pods
                    || !self.interaction.emoji_catalogue
                {
                    return Err(ApiError::new("invalid_tab", "Emoji catalogue is not open"));
                }
                if group
                    .as_ref()
                    .is_some_and(|name| !pod_metadata::emoji_groups().contains(name))
                {
                    return Err(ApiError::new("invalid_category", "Unknown emoji category"));
                }
                if self.interaction.emoji_category != group {
                    self.interaction.reset_context();
                    self.interaction.emoji_category = group;
                }
                Ok(serde_json::json!(self.interaction))
            }
            Command::SetEmojiCatalogue { enabled } => {
                if self.interaction.tab != interaction::ShelfTab::Pods {
                    return Err(ApiError::new(
                        "invalid_tab",
                        "Emoji catalogue is available in Pods",
                    ));
                }
                if enabled != self.interaction.emoji_catalogue {
                    self.interaction.reset_context();
                    self.interaction.emoji_catalogue = enabled;
                    self.interaction.emoji_category = None;
                }
                Ok(serde_json::json!(self.interaction))
            }
            Command::CopyEmojiSelectionToPods => {
                if self.interaction.tab != interaction::ShelfTab::Pods
                    || !self.interaction.emoji_catalogue
                {
                    return Err(ApiError::new("invalid_tab", "Emoji catalogue is not open"));
                }
                let ids = if self.interaction.selected.is_empty() {
                    self.interaction.cursor.into_iter().collect::<Vec<_>>()
                } else {
                    self.interaction.selected.clone()
                };
                if ids.is_empty() || ids.len() > 10000 {
                    return Err(ApiError::new("invalid_selection", "Select 1..10000 emoji"));
                }
                let mut texts = Vec::new();
                for id in ids {
                    let entry = pods::emoji_for_id(id).ok_or_else(|| {
                        ApiError::new("invalid_selection", "Invalid emoji selection")
                    })?;
                    texts.push(entry.text.clone());
                }
                let mut results = Vec::new();
                for text in texts {
                    let result = self.dispatch(Command::IngestText {
                        text: text.clone(),
                        source: "emoji_catalogue".into(),
                    });
                    results.push(match result {
                        Ok(event) => serde_json::json!({"emoji":text,"ok":true,"event":event}),
                        Err(error) => serde_json::json!({"emoji":text,"ok":false,"error":error}),
                    });
                }
                Ok(serde_json::json!({"items":results}))
            }
            Command::DescribePod { id } => self.describe_pod(id),
            Command::SetTabGlobalHotkey { tab, binding } => {
                let mut settings = self.settings.clone();
                if let Some(binding) = binding.filter(|binding| !binding.trim().is_empty()) {
                    let parsed = overlay::Hotkey::parse(&binding)
                        .map_err(|e| ApiError::new(&e.code, e.message))?;
                    settings.tab_hotkeys.insert(tab, parsed.canonical());
                } else {
                    settings.tab_hotkeys.remove(&tab);
                }
                settings
                    .validate_tab_hotkeys()
                    .map_err(|e| ApiError::new(&e.code, e.message))?;
                self.dispatch(Command::SetSettings { settings })
            }
            Command::SummonTabOverlay {
                tab,
                owner_window,
                capture,
            } => {
                if self.overlay_copy.is_some() {
                    return Err(ApiError::new("paste_busy", "Вставка ещё выполняется"));
                }
                if !self.settings.tab_enabled(tab) {
                    return Err(ApiError::new(
                        "tab_disabled",
                        "Enable this tab in Settings → Tabs first",
                    ));
                }
                let captured = if let Some(capture) = capture {
                    Some(self.summon_captured_overlay(owner_window, capture)?)
                } else {
                    let foreground = self
                        .overlay_host
                        .foreground()
                        .map_err(|e| ApiError::new(&e.code, e.message))?;
                    let current = self
                        .overlay_host
                        .identity(foreground)
                        .map_err(|e| ApiError::new(&e.code, e.message))?;
                    let own = self
                        .overlay_host
                        .identity(owner_window)
                        .map_err(|e| ApiError::new(&e.code, e.message))?;
                    if current.pid != own.pid {
                        return Err(ApiError::new(
                            "foreground_changed",
                            "Katran is no longer the foreground application",
                        ));
                    }
                    None
                };
                self.select_tab(tab)?;
                self.interaction.settings_open = false;
                self.window_visible = true;
                Ok(serde_json::json!({"visible":true,"tab":tab,"capture":captured}))
            }
            Command::SummonCapturedOverlay {
                owner_window,
                capture,
            } => self.summon_captured_overlay(owner_window, capture),
            Command::SummonOverlay { owner_window } => self.summon_overlay(owner_window),
            Command::BeginPastePrevious { owner_window } => self.begin_paste_previous(owner_window),
            Command::BeginPasteNotionPage {
                owner_window,
                page_id,
                title,
            } => {
                self.begin_paste_with_copy(owner_window, Command::CopyNotionPage { page_id, title })
            }
            Command::BeginPasteCollectionPage {
                owner_window,
                id,
                revision,
                index,
            } => self.begin_paste_with_copy(
                owner_window,
                Command::CopyCollectionPage {
                    id,
                    revision,
                    index,
                },
            ),
            Command::CompletePastePrevious { owner_window } => {
                self.complete_paste_previous(owner_window)
            }
            Command::PreviewPath {
                path,
                revision,
                max_edge,
                image_only,
            } => preview_snapshot::preview_file(&path, &revision, max_edge, image_only, &self.root),
            Command::ReadDocumentPath { path, revision } => {
                preview_snapshot::read_document(&path, &revision)
            }
            Command::StageTransfer { items, cut } => self.stage_transfer(items, cut),
            Command::TransferSelection => self.transfer_selection(),
            Command::CopySelection => self.copy_selection(),
            Command::PasteToFolder => self.paste_to_folder(),
            Command::PasteFilesToFolder { paths } => self.paste_files_to_folder(paths),
            Command::PasteClipboardToFolder => self.paste_clipboard_to_folder(),
            Command::AddFolderFiles { ids } => self.import_from_folder(ids),
            Command::AddFiles { paths } => self.add_files(paths),
            Command::ChooseFolder { path } => self.choose_folder(path),
            Command::CurrentFolder => Ok(serde_json::json!({"path":self.work_folder.current()})),
            Command::ListKnownFolders => Ok(serde_json::json!({
                "items": known_folders::list(self.known_folder_provider.as_ref())
            })),
            Command::SearchFolders { query, limit } => {
                everything::search_folders(&query, limit as usize)
                    .map(|v| serde_json::json!(v))
                    .map_err(|e| ApiError::new(&e.code, e.message))
            }
            Command::NotionStatus => Ok(serde_json::json!({"configured": notion::configured()})),
            Command::GetNotionReaderPreferences | Command::GetTextReaderPreferences => {
                let key = if matches!(command, Command::GetTextReaderPreferences) {
                    "text_reader"
                } else {
                    "notion_reader"
                };
                use rusqlite::OptionalExtension;
                let document: Option<String> = self
                    .db
                    .query_row(
                        "SELECT document FROM preferences WHERE key=?1",
                        [key],
                        |row| row.get(0),
                    )
                    .optional()?;
                let preferences: settings::NotionReaderPreferences = document
                    .and_then(|document| serde_json::from_str(&document).ok())
                    .filter(|value: &settings::NotionReaderPreferences| {
                        (80..=200).contains(&value.text_percent)
                    })
                    .unwrap_or_default();
                Ok(serde_json::json!(preferences))
            }
            Command::SetNotionReaderPreferences { preferences }
            | Command::SetTextReaderPreferences { preferences } => {
                let key = if matches!(command, Command::SetTextReaderPreferences { .. }) {
                    "text_reader"
                } else {
                    "notion_reader"
                };
                if !(80..=200).contains(&preferences.text_percent) {
                    return Err(ApiError::new(
                        "invalid_settings",
                        "Reader text scale must be between 80 and 200 percent",
                    ));
                }
                let document = serde_json::json!(preferences);
                self.db.execute("INSERT INTO preferences(key,document) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET document=excluded.document", rusqlite::params![key, document.to_string()])?;
                Ok(document)
            }
            Command::ListSavedNotionPages { favorites } => {
                let pages = notion::saved_pages(&self.root, favorites)?;
                if favorites {
                    Ok(
                        serde_json::json!({"pages": pages, "history": notion::saved_favorites(&self.root)?}),
                    )
                } else {
                    Ok(
                        serde_json::json!({"pages": pages, "history": notion::saved_history(&self.root)?}),
                    )
                }
            }
            Command::RecordNotionDatabaseVisit { source_id, title } => {
                notion::record_database_visit(&self.root, &source_id, &title)?;
                Ok(serde_json::json!({"recorded": true}))
            }
            Command::CopyNotionPageFields { pages } => self.copy_notion_page_fields(&pages),
            Command::CopyNotionPageLinks { pages } => self.copy_notion_page_links(&pages),
            Command::CopyNotionTable { rows } => self.copy_notion_table(rows),
            Command::CopyNotionSourceId { source_id } => {
                let input = source_id.trim();
                let id = notion::canonical_id(input.strip_prefix("collection://").unwrap_or(input))
                    .ok_or_else(|| {
                        ApiError::new("notion_source", "Invalid Notion data source ID")
                    })?;
                self.publish_text_result(serde_json::json!({"merged":true,"text":id}))
            }
            Command::CopyNotionReaderSelection { text } => {
                if text.contains('\0') {
                    return Err(ApiError::new("invalid_text", "Clipboard text contains NUL"));
                }
                let prepared = text_fragments::prepare(
                    &self.root,
                    self.quota,
                    &text,
                    "notion_reader",
                    &self.ingest_origin,
                    &self.reference_paths()?,
                )?;
                let id =
                    storage::commit_prepared_bytes(&mut self.db, &self.root, self.quota, prepared)?;
                match self.publish_text_result(serde_json::json!({
                    "merged": true, "text": text, "items": [{"id": id}]
                })) {
                    Ok(mut reply) => {
                        reply["saved_id"] = serde_json::json!(id);
                        Ok(reply)
                    }
                    Err(error) => Ok(
                        serde_json::json!({"saved_id":id,"text_copied":false,"clipboard_error":error.message}),
                    ),
                }
            }
            Command::OpenNotionPage { page } => {
                let url = page.browser_url()?;
                {
                    let launcher = self.file_launcher.lock().map_err(|_| {
                        ApiError::new("open_busy", "Could not use the default browser")
                    })?;
                    open_file::open_url(&url, launcher.as_ref())?;
                }
                let _ = notion::record_visit(&self.root, &page);
                Ok(serde_json::json!({"opened": true}))
            }
            Command::ToggleFavoriteNotionPage { page } => {
                Ok(serde_json::json!({"favorite": notion::toggle_favorite(&self.root, &page)?}))
            }
            Command::ToggleNotionDatabaseFavorite { source_id, title } => Ok(
                serde_json::json!({"favorite": notion::toggle_database_favorite(&self.root, &source_id, &title)?}),
            ),
            Command::SetNotionToken { token } => {
                notion::set_token(token)?;
                Ok(serde_json::json!({"configured": notion::configured()}))
            }
            command @ (Command::SearchNotionPages { .. }
            | Command::SearchNotionDatabases { .. }
            | Command::QueryNotionDatabase { .. }
            | Command::PrepareNotionPagesDrag { .. }
            | Command::ReadNotionPageExcerpt { .. }
            | Command::ReadNotionPage { .. }
            | Command::CopyNotionPage { .. }) => self.begin_job(command),
            Command::SearchFoldersSemantic { .. } | Command::SearchFoldersSemanticPage { .. } => {
                Err(ApiError::new(
                    "background_required",
                    "Folder AI search must run as a background job",
                ))
            }
            Command::FolderHistory { query } => self.folder_entries(false, &query),
            Command::FolderRecovery => {
                let path = self
                    .work_folder
                    .current()
                    .ok_or_else(|| ApiError::new("folder_not_selected", "Choose a folder first"))?;
                safe_recycle::list_recovery(path)
            }
            Command::FavoriteFolders { query } => self.folder_entries(true, &query),
            Command::ListFolderShortcuts => {
                Ok(serde_json::json!({"items": folder_shortcuts::list(&self.root)?}))
            }
            Command::SetFolderShortcut { key, path } => {
                folder_shortcuts::set(&self.root, &key, &path)?;
                Ok(serde_json::json!({"saved": true}))
            }
            Command::RemoveFolderShortcut { key } => {
                folder_shortcuts::remove(&self.root, &key)?;
                Ok(serde_json::json!({"removed": true}))
            }
            Command::ToggleFavoriteFolder => {
                let path = self
                    .work_folder
                    .current()
                    .ok_or_else(|| ApiError::new("no_folder", "Choose a working folder first"))?;
                Ok(serde_json::json!({"favorite":pinned::toggle_favorite(&self.db,path)?}))
            }
            Command::ToggleFavoriteFolderPath { path } => {
                Ok(serde_json::json!({"favorite":pinned::toggle_favorite_path(&self.db,&path)?}))
            }
            Command::ClearFolderHistory { confirmed } => {
                if !confirmed {
                    Ok(serde_json::json!({"confirmation_required":true}))
                } else {
                    pinned::clear_folder_history(&self.db)?;
                    Ok(serde_json::json!({"cleared":true}))
                }
            }
            Command::TogglePins { ids } => {
                if ids.iter().any(|id| pods::is_emoji_id(*id)) {
                    return Err(ApiError::new(
                        "read_only",
                        "Emoji catalogue entries are read-only",
                    ));
                }
                self.toggle_pins(ids)
            }
            Command::GetPinnedProperties { id } => Ok(
                serde_json::json!({"properties":pinned::properties(&self.db,id)?,"tags":pinned::tags(&self.db,id)?}),
            ),
            Command::SetPinnedProperties {
                id,
                display_name,
                opener,
            } => {
                if pods::is_emoji_id(id) {
                    return Err(ApiError::new(
                        "read_only",
                        "Emoji catalogue entries are read-only",
                    ));
                }
                self.validate_pinned_opener(id, &opener)?;
                let value = pinned::set_properties(&self.db, id, display_name, opener)?;
                self.interaction.view_generation = self.interaction.view_generation.wrapping_add(1);
                Ok(serde_json::json!(value))
            }
            Command::SetPinnedTags { id, tags } => {
                if pods::is_emoji_id(id) {
                    return Err(ApiError::new(
                        "read_only",
                        "Emoji catalogue entries are read-only",
                    ));
                }
                let value = pinned::set_tags(&self.db, id, &tags)?;
                self.interaction.view_generation = self.interaction.view_generation.wrapping_add(1);
                Ok(serde_json::json!({"tags":value}))
            }
            Command::PinnedTags => self.pinned_tags(),
            Command::FilterPinnedTag { tag } => {
                if self.interaction.tab == interaction::ShelfTab::All {
                    return Err(ApiError::new(
                        "folder_has_no_tags",
                        "Folder has no tag filters",
                    ));
                }
                let tag = tag
                    .map(|t| t.trim().to_lowercase())
                    .filter(|t| !t.is_empty());
                let next = if self.interaction.tag_filter == tag {
                    None
                } else {
                    tag
                };
                self.interaction.reset_context();
                self.interaction.pinned_only = true;
                self.interaction.tag_filter = next;
                self.interaction.reselect_after_transform();
                Ok(serde_json::json!(self.interaction))
            }
            Command::ListTagSlots => self.list_tag_slots(),
            Command::ListTagSlotsForTab { tab } => self.list_tag_slots_for_tab(tab),
            Command::SaveTagSlotForTab { tab, slot } => self.save_tag_slot_for_tab(tab, slot),
            Command::SaveTagSlotChecked {
                tab,
                slot,
                expected_revision,
            } => self.save_tag_slot_checked(tab, slot, expected_revision),
            Command::ReorderTagSlots {
                tab,
                order,
                expected_revision,
            } => self.reorder_tag_slots(tab, order, expected_revision),
            Command::SaveTagSlot { slot } => self.save_tag_slot(slot),
            Command::AssignTagSlot { ids, slot } => {
                if ids.iter().any(|id| pods::is_emoji_id(*id)) {
                    return Err(ApiError::new(
                        "read_only",
                        "Emoji catalogue entries are read-only",
                    ));
                }
                self.assign_tag_slot(ids, slot)
            }
            Command::GetTagSlot { id } => self.get_tag_slot(id),
            Command::GetTagSlots { ids } => self.get_tag_slots(ids),
            Command::GetLinkVisual { id } => self.get_link_visual(id, false),
            Command::RefreshLinkVisual { id } => self.get_link_visual(id, true),
            Command::ListLinkIds { after_id, limit } => self.list_link_visual_ids(after_id, limit),
            Command::FilterTagSlot { slot } => self.filter_tag_slot(slot),
            Command::GetUpdateStatus => Ok(self.update_status.clone()),
            Command::CheckUpdates => {
                let status = self.updater.check()?;
                self.accept_update_check(status)
            }
            Command::InstallUpdate => {
                let release = self.checked_update.clone().ok_or_else(|| {
                    ApiError::new("update_not_checked", "Check for an available update first")
                })?;
                let prepared = self.updater.prepare(&release)?;
                let installed = self.updater.commit(prepared)?;
                self.accept_update_install(installed)
            }
            Command::BeginJob { command } => self.begin_job(*command),
            Command::PollJob { job_id } => self.poll_job(job_id),
            Command::CancelJob { job_id } => Ok(serde_json::json!(self.jobs.cancel(job_id)?)),
            Command::EnsurePreviewBackend => quicklook_backend::warmup(),
            Command::PreviewBackendStatus => quicklook_backend::status(),
            Command::EnsureSources => self.ensure_sources(),
            Command::PollSources { limit } => self.poll_sources(limit),
            Command::SourceStatus => {
                Ok(serde_json::json!({"sources":self.source_runtime.statuses()}))
            }
            Command::RescanSource { source_id } => {
                self.ensure_sources()?;
                self.source_runtime.rescan(source_id)?;
                Ok(serde_json::json!({"scheduled":true,"sources":self.source_runtime.statuses()}))
            }
            Command::AdjustDensity { delta } => {
                // Mini stream has a fixed compact row height; preserve both other densities.
                if self.interaction.view == interaction::View::Details {
                    return Ok(serde_json::json!(&self.settings));
                }
                let mut settings = self.settings.clone();
                let tab = self.interaction.tab;
                let prefs = settings
                    .tab_preferences
                    .get_mut(&tab)
                    .expect("tab preferences initialized");
                if (tab == interaction::ShelfTab::Pods || tab == interaction::ShelfTab::Links)
                    && self.interaction.view == interaction::View::Gallery
                {
                    prefs.compact_columns = density::adjust_density(prefs.compact_columns, delta);
                    if tab == interaction::ShelfTab::Pods {
                        settings.pods_columns = prefs.compact_columns;
                    } else {
                        settings.links_columns = prefs.compact_columns;
                    }
                } else {
                    match self.interaction.view {
                        interaction::View::Gallery => {
                            prefs.gallery_columns =
                                density::adjust_density(prefs.gallery_columns, delta);
                            settings.gallery_columns = prefs.gallery_columns;
                        }
                        interaction::View::List => {
                            prefs.stream_rows = density::adjust_density(prefs.stream_rows, delta);
                            settings.stream_rows = prefs.stream_rows;
                        }
                        interaction::View::Details => unreachable!("handled above"),
                    }
                }
                self.dispatch(Command::SetSettings { settings })
            }
            Command::CommitFolderCandidates { .. } => Err(ApiError::new(
                "untrusted_worker_result",
                "Prepared source results are accepted only from the domain supervisor",
            )),
            Command::ScreenshotMatchInputs => self.screenshot_match_inputs(),
            Command::CommitScreenshotMatches { .. } => Err(ApiError::new(
                "untrusted_worker_result",
                "Pixel identity must be verified by the domain worker",
            )),
            Command::IngestText { text, source } => {
                if pods::is_pod(&text) {
                    self.check_pods_enabled()?;
                } else {
                    self.check_text_enabled()?;
                }
                validate_source(&source)?;
                let prepared = text_fragments::prepare(
                    &self.root,
                    self.quota,
                    &text,
                    &source,
                    &self.ingest_origin,
                    &self.reference_paths()?,
                )?;
                let id =
                    storage::commit_prepared_bytes(&mut self.db, &self.root, self.quota, prepared)?;
                Ok(serde_json::json!(self.get(id)?))
            }
            Command::IngestTable { rows, source } => {
                self.ingest_table(table_fragments::Table { rows }, &source)
            }
            Command::IngestTableTsv { text, source } => {
                self.check_tables_enabled()?;
                let table =
                    table_fragments::parse_tsv(&text, true).map_err(table_service::invalid)?;
                self.ingest_table(table, &source)
            }
            Command::IngestTableHtml { html, source } => {
                self.check_tables_enabled()?;
                let table = table_fragments::parse_html(&html).map_err(table_service::invalid)?;
                self.ingest_table(table, &source)
            }
            Command::GetTable { id } => self.get_table(id),
            Command::CopyTables { items } => self.copy_tables(items),
            Command::GetLink { id } => self.get_link(id),
            Command::CopyLinks { items } => self.copy_links(&items),
            Command::IngestLink { url, source } => {
                self.check_links_enabled()?;
                validate_source(&source)?;
                let prepared = link_fragments::prepare(
                    &self.root,
                    self.quota,
                    &url,
                    &source,
                    &self.ingest_origin,
                    &self.reference_paths()?,
                )?;
                let id =
                    storage::commit_prepared_bytes(&mut self.db, &self.root, self.quota, prepared)?;
                Ok(serde_json::json!(self.get(id)?))
            }
            Command::GetText { id } => self.get_text(id),
            Command::MoveToPages => self.move_to_pages(),
            Command::OpenPagesVault => self.open_pages_vault(true),
            Command::ShowPagesFolder => self.open_pages_vault(false),
            Command::OpenPageAttachment { id, target } => self.open_page_attachment(id, &target),
            Command::ApplyTextDraft { id } => self.apply_text_draft(id),
            Command::ShowTextVault => {
                let vault = text_vault::vault(&self.root, true)?;
                let launcher = self
                    .file_launcher
                    .lock()
                    .map_err(|_| ApiError::new("open_busy", "File launcher lock poisoned"))?;
                launcher.authorize()?;
                launcher.launch(&vault, open_file::Operation::Open)?;
                Ok(serde_json::json!({"text_vault_path": text_vault::display_path(&vault)?}))
            }
            Command::GetDocumentText { id } => self.get_document_text(id),
            Command::MergeText { items, separator } => self.merge_text(&items, &separator),
            Command::CopyText { items, separator } => self.copy_text(&items, &separator),
            Command::CopySelectedObjects => {
                let items = self.selected_refs()?;
                self.dispatch(Command::CopySmart { items })
            }
            Command::CopySelectionAction => {
                if self.interaction.tab != interaction::ShelfTab::Pods
                    || !self.interaction.emoji_catalogue
                {
                    return self.dispatch(Command::CopySelectedObjects);
                }
                let saved = self.dispatch(Command::CopyEmojiSelectionToPods)?;
                let all_saved = saved["items"]
                    .as_array()
                    .is_some_and(|items| items.iter().all(|item| item["ok"] == true));
                let clipboard = if all_saved {
                    match self.dispatch(Command::CopySelectedObjects) {
                        Ok(result) if result["text_copied"] == true => {
                            serde_json::json!({"status":"copied", "result":result})
                        }
                        Ok(result) => serde_json::json!({"status":"failed", "result":result}),
                        Err(error) => serde_json::json!({"status":"failed", "error":error}),
                    }
                } else {
                    serde_json::json!({"status":"skipped"})
                };
                Ok(
                    serde_json::json!({"emoji_copy":true, "items":saved["items"], "clipboard":clipboard}),
                )
            }
            Command::CopySmart { items } => {
                if self.selection_is_tables(&items)? {
                    self.copy_tables(items)
                } else if self.selection_is_links(&items)? {
                    self.copy_links(&items)
                } else if self.selection_is_text(&items)? {
                    self.copy_text(
                        &items,
                        if self.selection_is_pods(&items)? {
                            ""
                        } else {
                            "\n\n"
                        },
                    )
                } else {
                    self.dispatch(Command::CopyEventsChecked { items })
                }
            }
            Command::CopySelectedText => {
                let items = self.selected_refs()?;
                self.copy_text(&items, "\n\n")
            }
            Command::ListOpenApps { id } => self.list_open_apps(id),
            Command::OpenWithApp { token, app_id } => self.open_with_app(&token, app_id),
            Command::ReleaseOpenApps { token } => {
                Ok(serde_json::json!({"released":self.app_sessions.release(&token)}))
            }
            Command::Tabs => Ok(self.tabs()),
            Command::SetTabEnabled { tab, enabled } => self.set_tab_enabled(tab, enabled),
            Command::ToggleTabEnabled { tab } => {
                self.set_tab_enabled(tab, !self.settings.tab_enabled(tab))
            }
            Command::ShowTabSettings => {
                self.interaction.settings_section = 2;
                self.interaction.settings_open = true;
                Ok(serde_json::json!(self.interaction))
            }
            Command::ShowTagSettings => {
                self.interaction.settings_section = 5;
                self.interaction.settings_open = true;
                Ok(serde_json::json!(self.interaction))
            }
            Command::OpenFile { id, operation } => {
                let event = self.get(id)?;
                if id > 0
                    && operation == open_file::Operation::Open
                    && self.pinned_app_launcher(&event)?.is_some()
                {
                    return self.open_pinned_default(&event);
                }
                let launcher = self
                    .file_launcher
                    .lock()
                    .map_err(|_| ApiError::new("open_busy", "File launcher lock poisoned"))?;
                if pages::is_id(id)
                    && file_types::is_markdown(&event.path)
                    && operation == open_file::Operation::Open
                {
                    pages::open_note(&event, launcher.as_ref())
                } else if self.interaction.tab == interaction::ShelfTab::Text
                    && event.kind == EventKind::TextFragment
                    && operation == open_file::Operation::Open
                {
                    text_vault::open_draft(&self.root, &event, launcher.as_ref())
                } else if event.kind == EventKind::LinkFragment
                    && operation == open_file::Operation::Open
                {
                    open_file::execute_link(&event, launcher.as_ref())
                } else {
                    open_file::execute_with_cache(
                        &event,
                        operation,
                        launcher.as_ref(),
                        &self.root,
                        self.quota,
                    )
                }
            }
            Command::SelectTabPosition { position } => {
                let tab = tab_layout::tab_at_visible(&self.settings.visible_tabs(), position)?;
                self.interaction.select_position(tab);
                Ok(serde_json::json!(self.interaction))
            }
            Command::TogglePinnedView => {
                if self.interaction.tab == interaction::ShelfTab::All {
                    return Err(ApiError::new(
                        "folder_has_no_pins",
                        "Folder has no pinned view",
                    ));
                }
                self.interaction.toggle_pinned_only();
                Ok(serde_json::json!(self.interaction))
            }
            Command::NavigateTab { delta } => self.navigate_tab(delta),
            Command::MoveTab { tab, index } => {
                let mut settings = self.settings.clone();
                let visible = settings.visible_tabs();
                let target = visible.get(index).ok_or_else(|| {
                    ApiError::new("invalid_tab_position", "No visible tab at this position")
                })?;
                if !settings.tab_enabled(tab) {
                    return Err(ApiError::new("tab_disabled", "Cannot drag a disabled tab"));
                }
                let target_index = settings.tab_order.iter().position(|t| t == target).unwrap();
                tab_layout::reorder(&mut settings.tab_order, tab, target_index)
                    .map_err(|e| ApiError::new("invalid_tab_order", e))?;
                self.dispatch(Command::SetSettings { settings })
            }
            Command::SetTab { tab } => self.select_tab(tab),
            Command::ToggleTab => {
                self.normalize_tabs();
                self.interaction.toggle_tab();
                Ok(serde_json::json!(self.interaction))
            }
            Command::BrowseShelf {
                query,
                limit,
                after_id,
            } => {
                let result = self.browse_shelf(&query, limit, after_id)?;
                self.interaction.browse_query = query;
                Ok(result)
            }
            Command::BrowseShelfSorted {
                query,
                limit,
                cursor,
            } => {
                let result = self.browse_shelf_sorted(&query, limit, cursor.as_deref())?;
                self.interaction.browse_query = query;
                Ok(result)
            }
            Command::BrowseTabSnapshot { tab, query, limit } => {
                self.browse_tab_snapshot(tab, &query, limit)
            }
            Command::CatalogueStamp => self.catalogue_stamp(),
            Command::SetSort {
                mode,
                reverse,
                seed,
            } => {
                if mode == sorting::SortMode::Tags
                    && matches!(self.interaction.tab, interaction::ShelfTab::All)
                {
                    return Err(ApiError::new(
                        "folder_has_no_tags",
                        "Folder does not support tag sorting",
                    ));
                }
                let mut settings = self.settings.clone();
                settings.sort = sorting::SortSpec {
                    mode,
                    reverse,
                    seed: seed.unwrap_or_else(|| {
                        if mode == sorting::SortMode::Shuffle {
                            self.interaction.sort.seed.wrapping_add(now_ms() as u64 | 1)
                        } else {
                            self.interaction.sort.seed
                        }
                    }),
                }
                .normalized();
                settings
                    .tab_preferences
                    .get_mut(&self.interaction.tab)
                    .expect("tab preferences initialized")
                    .sort = settings.sort;
                let changed = self.interaction.sort != settings.sort;
                self.dispatch(Command::SetSettings { settings })?;
                if changed {
                    self.interaction.reselect_after_transform();
                }
                Ok(serde_json::json!(self.interaction))
            }
            Command::MovePinned { id, direction } => {
                let result = self.move_visible_pinned(id, direction)?;
                if result.moved {
                    self.interaction.view_generation =
                        self.interaction.view_generation.wrapping_add(1);
                }
                Ok(serde_json::json!(result))
            }
            Command::ScanSharex => self.dispatch(Command::RescanSource {
                source_id: source_policy::SourceId::Sharex,
            }),
            Command::ScanDownloads => self.dispatch(Command::RescanSource {
                source_id: source_policy::SourceId::Downloads,
            }),
            Command::CaptureClipboard { trigger } => self.capture_from_event(trigger),
            Command::ActivateWindow => {
                self.interaction.activation_serial =
                    self.interaction.activation_serial.wrapping_add(1);
                Ok(
                    serde_json::json!({"activation_requested": true, "serial": self.interaction.activation_serial}),
                )
            }
            Command::TableViewGeometry { viewport, content } => {
                self.require_table_view()?;
                self.interaction.table_view.geometry(viewport, content)
            }
            Command::ZoomTableView {
                multiplier,
                anchor,
                viewport,
                content,
            } => {
                self.require_table_view()?;
                self.interaction
                    .table_view
                    .zoom(multiplier, anchor, viewport, content)?;
                Ok(serde_json::json!(self.interaction))
            }
            Command::PanTableView {
                delta,
                viewport,
                content,
            } => {
                self.require_table_view()?;
                self.interaction.table_view.pan(delta, viewport, content)?;
                Ok(serde_json::json!(self.interaction))
            }
            Command::FitTableView { viewport, content } => {
                self.require_table_view()?;
                self.interaction.table_view.fit(viewport, content)?;
                Ok(serde_json::json!(self.interaction))
            }
            Command::ResetTableView => {
                self.require_table_view()?;
                self.interaction.table_view = Default::default();
                Ok(serde_json::json!(self.interaction))
            }
            Command::PreviewGeometry { viewport, fitted } => {
                if self.interaction.preview.is_none() {
                    return Err(ApiError::new(
                        "preview_closed",
                        "Open an image preview first",
                    ));
                }
                self.interaction.preview_view.geometry(viewport, fitted)
            }
            Command::ZoomPreview {
                multiplier,
                anchor,
                viewport,
                fitted,
            } => {
                if self.interaction.preview.is_none() {
                    return Err(ApiError::new(
                        "preview_closed",
                        "Open an image preview first",
                    ));
                }
                self.interaction
                    .preview_view
                    .zoom(multiplier, anchor, viewport, fitted)?;
                Ok(serde_json::json!(self.interaction))
            }
            Command::PanPreview {
                delta,
                viewport,
                fitted,
            } => {
                if self.interaction.preview.is_none() {
                    return Err(ApiError::new(
                        "preview_closed",
                        "Open an image preview first",
                    ));
                }
                self.interaction.preview_view.pan(delta, viewport, fitted)?;
                Ok(serde_json::json!(self.interaction))
            }
            Command::PreviewExternal { id } => {
                let event = self.get(id)?;
                if image_collection::is_managed(&event) {
                    self.begin_job(Command::PreviewExternal { id })
                } else {
                    self.preview_external(id)
                }
            }
            command @ Command::PreviewPublishedTranslation { .. } => self.begin_job(command),
            Command::TogglePreview => {
                if self.interaction.preview.is_some() {
                    self.interaction.set_preview(None);
                    Ok(serde_json::json!(self.interaction))
                } else {
                    self.open_shelf_preview()
                }
            }
            Command::NavigatePreview { delta } => {
                if self.interaction.preview.is_some() {
                    self.interaction
                        .navigate(delta, interaction::SelectionMode::Replace);
                    self.interaction.set_preview(self.interaction.cursor);
                }
                Ok(serde_json::json!(self.interaction))
            }
            Command::DragEventsChecked { items } => self.prepare_drag(items),
            Command::RunPreparedDrag {
                token,
                owner_window,
            } => self.run_prepared_drag(&token, owner_window),
            Command::CancelPreparedDrag { token } => self.cancel_prepared_drag(&token),
            Command::MaintainCache => {
                let before = self.usage()?;
                storage::initialize(&self.db, &self.root)?;
                Ok(serde_json::json!({"reclaimed_blob_bytes":before.saturating_sub(self.usage()?)}))
            }
            Command::CopyEventsChecked { items } => {
                if items.is_empty() {
                    return Err(ApiError::new("invalid_argument", "No selected objects"));
                }
                for item in &items {
                    let event = self.get(item.id).map_err(|_| {
                        ApiError::new(
                            "stale_selection",
                            "Selection no longer exists; refresh the shelf",
                        )
                    })?;
                    if event.revision != item.revision {
                        return Err(ApiError::new(
                            "stale_selection",
                            "Selected content changed; refresh before copying",
                        ));
                    }
                    if let Some(expected) = event.revision.strip_prefix("ref:")
                        && preview::content_hash(&event.path)? != expected
                    {
                        return Err(ApiError::new(
                            "stale_selection",
                            "Source contents changed; copy the current source again",
                        ));
                    }
                }
                self.dispatch(Command::CopyEvents {
                    ids: items.into_iter().map(|i| i.id).collect(),
                })
            }
            Command::CopyEvents { ids } => {
                if ids.is_empty() || ids.len() > 1000 {
                    return Err(ApiError::new(
                        "invalid_argument",
                        "Expected 1..1000 selected events",
                    ));
                }
                let mut unique = std::collections::HashSet::new();
                let events = ids
                    .into_iter()
                    .filter(|id| unique.insert(*id))
                    .map(|id| self.get(id))
                    .collect::<Result<Vec<_>>>()?;
                let mut plan = copy_out::prepare_with_budget(&self.root, &events, self.quota)
                    .map_err(|e| ApiError::new("copy_error", e))?;
                let references = {
                    let mut statement = self
                        .db
                        .prepare("SELECT path FROM events WHERE blob_hash IS NULL")?;
                    statement
                        .query_map([], |r| r.get::<_, String>(0))?
                        .collect::<std::result::Result<Vec<_>, _>>()?
                };
                plan.protect_references(
                    &references
                        .into_iter()
                        .map(PathBuf::from)
                        .collect::<Vec<_>>(),
                )
                .map_err(|e| ApiError::new("copy_error", e))?;
                let receipt = copy_out::commit(&plan, &mut copy_out::NativeClipboard)
                    .map_err(|e| ApiError::new("clipboard_error", e))?;
                if receipt.failures.is_empty() {
                    self.record_selection_publication(
                        receipt.sequence,
                        &events.iter().map(|event| event.id).collect::<Vec<_>>(),
                    );
                } else {
                    self.record_clipboard_publication(receipt.sequence);
                }
                Ok(
                    serde_json::json!({"copied":receipt.count,"clipboard_sequence":receipt.sequence,"failures":receipt.failures,"warnings":receipt.warnings,"publication":receipt.publication}),
                )
            }
            Command::IngestWithOrigin { origin, command } => {
                if !matches!(
                    *command,
                    Command::IngestPath { .. }
                        | Command::IngestBytes { .. }
                        | Command::IngestText { .. }
                        | Command::IngestTable { .. }
                        | Command::IngestTableTsv { .. }
                        | Command::IngestTableHtml { .. }
                ) {
                    return Err(ApiError::new(
                        "invalid_argument",
                        "Expected ingest_path or ingest_bytes",
                    ));
                }
                let clipboard_source = match command.as_ref() {
                    Command::IngestPath { source, .. }
                    | Command::IngestBytes { source, .. }
                    | Command::IngestText { source, .. }
                    | Command::IngestTable { source, .. }
                    | Command::IngestTableTsv { source, .. }
                    | Command::IngestTableHtml { source, .. } => source.starts_with("clipboard_"),
                    _ => false,
                };
                if clipboard_source
                    && origin
                        .source_app
                        .as_deref()
                        .is_some_and(|app| app.eq_ignore_ascii_case("sharex"))
                {
                    return Ok(
                        serde_json::json!({"ignored":true,"reason":"sharex_uses_folder_source"}),
                    );
                }
                self.ingest_origin = origin;
                let result = self.dispatch(*command);
                self.ingest_origin = origin::Origin::default();
                result
            }
            Command::DeleteSelection { ids, confirmed } => {
                if ids.iter().any(|id| pods::is_emoji_id(*id)) {
                    return Err(ApiError::new(
                        "read_only",
                        "Emoji catalogue entries are read-only",
                    ));
                }
                if ids.iter().any(|id| pages::is_id(*id)) {
                    self.delete_pages_selection(ids, confirmed)
                } else if ids.iter().any(|id| desktop_projection::is_desktop_id(*id)) {
                    self.delete_desktop_selection(ids, confirmed)
                } else if ids.iter().any(|id| *id < 0) {
                    self.delete_folder_selection(ids, confirmed)
                } else {
                    self.delete_selection(ids, confirmed)
                }
            }
            Command::DeleteEvents { ids, confirmed } => {
                if ids.iter().any(|id| pods::is_emoji_id(*id)) {
                    return Err(ApiError::new(
                        "read_only",
                        "Emoji catalogue entries are read-only",
                    ));
                }
                let result =
                    delete_shelf::delete_events(&mut self.db, &self.root, &ids, confirmed)?;
                if result.deleted > 0 {
                    self.interaction
                        .selected
                        .retain(|id| !result.ids.contains(id));
                    if self
                        .interaction
                        .preview
                        .is_some_and(|id| result.ids.contains(&id))
                    {
                        self.interaction.set_preview(None);
                    }
                }
                Ok(serde_json::json!(result))
            }
            Command::Shortcuts => Ok(serde_json::json!(self.shortcuts.catalogue())),
            Command::ShelfSearchHistory { query } => Ok(serde_json::json!(search_history::update(
                &self.root,
                self.interaction.tab,
                query
            )?)),
            Command::SetSecondShortcut { id, binding } => self
                .shortcuts
                .set_second(&self.root, &id, binding)
                .map(|items| serde_json::json!(items))
                .map_err(|e| ApiError::new(&e.code, e.message)),
            Command::SetShortcut {
                id,
                binding,
                replace,
                reset,
            } => self
                .shortcuts
                .set(&self.root, &id, binding, replace, reset)
                .map(|items| serde_json::json!(items))
                .map_err(|e| ApiError::new(&e.code, e.message)),
            Command::EmojiFonts => emoji_fonts::catalogue(&self.root, &self.settings.emoji_font),
            Command::ResolveEmojiFont { id } => emoji_fonts::resolve(&self.root, &id),
            Command::ImportEmojiFont { path } => {
                emoji_fonts::commit(&self.root, emoji_fonts::prepare(&path)?)
            }
            Command::GetSettings => Ok(serde_json::json!(self.settings)),
            Command::SetSettings { mut settings } => {
                // Older clients omit the new map. Preserve existing per-tab settings.
                for (tab, profile) in &self.settings.tab_preferences {
                    settings
                        .tab_preferences
                        .entry(*tab)
                        .or_insert_with(|| profile.clone());
                }
                settings.materialize_tab_preferences();
                // Legacy field edits affect the active tab unless that profile was explicitly edited.
                let tab = self.interaction.tab;
                let old = self.settings.tab_preferences(tab);
                let profile = settings
                    .tab_preferences
                    .get_mut(&tab)
                    .expect("tab preferences initialized");
                if settings.sort != self.settings.sort && profile.sort == old.sort {
                    profile.sort = settings.sort.normalized();
                }
                if settings.default_view != self.settings.default_view && profile.view == old.view {
                    profile.view = settings.default_view;
                }
                if settings.gallery_columns != self.settings.gallery_columns
                    && profile.gallery_columns == old.gallery_columns
                {
                    profile.gallery_columns = settings.gallery_columns;
                }
                if settings.stream_rows != self.settings.stream_rows
                    && profile.stream_rows == old.stream_rows
                {
                    profile.stream_rows = settings.stream_rows;
                }
                if tab == interaction::ShelfTab::Pods
                    && settings.pods_columns != self.settings.pods_columns
                    && profile.compact_columns == old.compact_columns
                {
                    profile.compact_columns = settings.pods_columns;
                }
                if tab == interaction::ShelfTab::Links
                    && settings.links_columns != self.settings.links_columns
                    && profile.compact_columns == old.compact_columns
                {
                    profile.compact_columns = settings.links_columns;
                }
                if settings.emoji_font != "apple" && settings.emoji_font != "system" {
                    let font = emoji_fonts::resolve(&self.root, &settings.emoji_font)?;
                    if font["available"] != true {
                        return Err(ApiError::new("invalid_font", "Шрифт эмодзи недоступен"));
                    }
                }
                if let Some(id) = &settings.theme.custom_background {
                    theme_backgrounds::get(&self.root, id)?;
                }
                if let Some(id) = &settings.theme.video_background {
                    if !video_backgrounds::valid_id(id) {
                        return Err(ApiError::new(
                            "invalid_video",
                            "Invalid video background ID",
                        ));
                    }
                    if settings.theme.video_is_enabled() {
                        video_backgrounds::get(&self.root, id)
                            .map_err(|e| ApiError::new("video_background_error", e))?;
                    }
                }
                settings
                    .canonicalize_tab_hotkeys()
                    .map_err(|e| ApiError::new(&e.code, e.message))?;
                settings
                    .validate(self.usage()?)
                    .map_err(|e| ApiError::new("invalid_settings", e))?;
                settings::write_profile(&self.db, &settings)?;
                if self.settings.sharex_folder != settings.sharex_folder {
                    self.sharex_scanner = Default::default();
                }
                if self.settings.downloads_folder != settings.downloads_folder
                    || self.settings.downloads_enabled != settings.downloads_enabled
                {
                    self.downloads_scanner = Default::default();
                }
                let sources_changed = self.settings.sharex_folder != settings.sharex_folder
                    || self.settings.snipping_tool_folder != settings.snipping_tool_folder
                    || self.settings.downloads_enabled != settings.downloads_enabled
                    || self.settings.downloads_folder != settings.downloads_folder
                    || self.settings.hidden_tabs != settings.hidden_tabs;
                if self.settings.tab_enabled(interaction::ShelfTab::Images)
                    != settings.tab_enabled(interaction::ShelfTab::Images)
                    || self.settings.tab_enabled(interaction::ShelfTab::Text)
                        != settings.tab_enabled(interaction::ShelfTab::Text)
                    || self.settings.tab_enabled(interaction::ShelfTab::Links)
                        != settings.tab_enabled(interaction::ShelfTab::Links)
                    || self.settings.tab_enabled(interaction::ShelfTab::Tables)
                        != settings.tab_enabled(interaction::ShelfTab::Tables)
                    || self.settings.tab_enabled(interaction::ShelfTab::Pods)
                        != settings.tab_enabled(interaction::ShelfTab::Pods)
                    || self.settings.tab_enabled(interaction::ShelfTab::Files)
                        != settings.tab_enabled(interaction::ShelfTab::Files)
                {
                    self.capture_events.cancel();
                }
                self.quota = settings.quota_bytes;
                self.settings = settings;
                self.interaction.apply_tab_preferences(&self.settings);
                self.normalize_tabs();
                if sources_changed {
                    self.source_configured = false;
                }
                self.configure_sources(self.source_runtime_started)?;
                Ok(serde_json::json!(self.settings))
            }
            Command::ShowSettings | Command::ShowActionsSettings => {
                self.interaction.settings_section =
                    if matches!(command, Command::ShowActionsSettings) {
                        settings::INTERFACE_SETTINGS_SECTION
                    } else {
                        0
                    };
                self.interaction.settings_open = true;
                Ok(serde_json::json!(self.interaction))
            }
            Command::CloseSettings => {
                self.interaction.settings_open = false;
                Ok(serde_json::json!(self.interaction))
            }
            Command::Search { query, limit } => {
                let events = storage::query_events(&self.db, &query, limit, None)?;
                let cursor = if events.len() == limit as usize {
                    events.last().map(|e| e.id)
                } else {
                    None
                };
                Ok(serde_json::json!({"events":events,"next_cursor":cursor}))
            }
            Command::SearchPage {
                query,
                limit,
                after_id,
            } => {
                let events = storage::query_events(&self.db, &query, limit, after_id)?;
                let cursor = if events.len() == limit as usize {
                    events.last().map(|e| e.id)
                } else {
                    None
                };
                Ok(serde_json::json!({"events":events,"next_cursor":cursor}))
            }
            Command::Interaction => Ok(serde_json::json!(self.interaction)),
            Command::ReselectFirstVisible => {
                self.interaction.reselect_after_transform();
                Ok(serde_json::json!(self.interaction))
            }
            Command::SetVisible { ids } => {
                self.interaction.visible(ids);
                Ok(serde_json::json!(self.interaction))
            }
            Command::Select { id, mode } => {
                self.interaction.select(id, mode);
                Ok(serde_json::json!(self.interaction))
            }
            Command::ClearSelection => {
                self.interaction.clear_selection();
                Ok(serde_json::json!(self.interaction))
            }
            Command::SelectAll => {
                if self
                    .interaction
                    .visible
                    .iter()
                    .any(|id| notion::is_folder_page_id(*id))
                {
                    self.interaction
                        .select_all(self.interaction.visible.clone());
                } else if self.interaction.tab == interaction::ShelfTab::All
                    && self.work_folder.current().is_none()
                {
                    self.interaction.select_all(Vec::new());
                } else {
                    let mut ids = Vec::new();
                    let mut cursor: Option<String> = None;
                    loop {
                        let page = self.browse_shelf_sorted(
                            &self.interaction.browse_query,
                            1000,
                            cursor.as_deref(),
                        )?;
                        let events = page["events"].as_array().ok_or_else(|| {
                            ApiError::new("invalid_page", "Shelf page has no events")
                        })?;
                        for event in events {
                            ids.push(event["id"].as_i64().ok_or_else(|| {
                                ApiError::new("invalid_page", "Shelf event has no ID")
                            })?);
                        }
                        cursor = page["next_cursor"].as_str().map(str::to_owned);
                        if cursor.is_none() {
                            break;
                        }
                    }
                    self.interaction.select_all(ids);
                }
                Ok(serde_json::json!(self.interaction))
            }
            Command::Navigate { delta, mode } => {
                self.interaction.navigate(delta, mode);
                Ok(serde_json::json!(self.interaction))
            }
            Command::SetView { view } => {
                let mut settings = self.settings.clone();
                settings
                    .tab_preferences
                    .get_mut(&self.interaction.tab)
                    .expect("tab preferences initialized")
                    .view = view;
                self.dispatch(Command::SetSettings { settings })?;
                Ok(serde_json::json!(self.interaction))
            }
            Command::OpenCurrent => self.open_shelf_preview(),
            Command::ClosePreview => {
                self.interaction.set_preview(None);
                Ok(serde_json::json!(self.interaction))
            }
            Command::Actions | Command::SortActions => {
                let sort_only = matches!(command, Command::SortActions);
                let background = (!sort_only).then(|| self.background_action_availability());
                let video = background
                    .is_some_and(|availability| self.action_available("video_pause", availability));
                let video_pause = if video {
                    self.media_pause_availability()
                } else {
                    serde_json::Value::Null
                };
                let video_capture = if video {
                    self.media_capture_availability()
                } else {
                    serde_json::Value::Null
                };
                let mut definitions: Vec<_> = actions::DEFS
                    .iter()
                    .filter(|d| {
                        d.in_palette
                            && !(d.id == "sort_tags"
                                && matches!(self.interaction.tab, interaction::ShelfTab::All))
                            && if sort_only {
                                d.id.starts_with("sort_")
                            } else {
                                self.action_available(d.id, background.expect("full palette"))
                            }
                    })
                    .collect();
                definitions.sort_by_key(|d| actions::palette_order(d.id));
                Ok(serde_json::Value::Array(definitions.into_iter().map(|d| {
                    let availability= match d.id { "video_pause"=>Some(&video_pause), "capture_video_frame"=>Some(&video_capture), _=>None };
                    let enabled=availability.is_none_or(|value|value["ready"]==true);
                    let reason=availability.filter(|_|!enabled).map(|value| {
                        if self.settings.language==settings::Language::English {
                            value["error"]["message"].as_str().unwrap_or("Open a video preview first")
                        } else {
                            match value["error"]["code"].as_str() {
                                Some("media_capture_requires_pause")=>"Поставьте видео на паузу",
                                Some("media_capture_busy"|"media_busy")=>"Дождитесь завершения текущего кадра",
                                _=>"Откройте видео в плеере",
                            }
                        }
                    });
                    serde_json::json!({
                        "id": d.id,
                        "label": self.action_label(d.id, if self.settings.language == settings::Language::English { actions::english_label(d.id, d.label) } else { actions::palette_label(d.id, d.label) }, background.unwrap_or_default()),
                        "group": if self.settings.language == settings::Language::English { actions::english_group(d.id, d.group) } else { actions::palette_group(d.id, d.group) },
                        "shortcut": self.shortcuts.binding(d.id),
                        "search_terms": actions::palette_terms(d.id),
                        "enabled":enabled,
                        "disabled_reason":reason,
                    })
                }).collect()))
            }
            Command::RunAction { id } => {
                match actions::resolve(&id, &self.interaction, self.capture_enabled) {
                    Some(actions::Dispatch::Command(command)) => self.dispatch(*command),
                    Some(actions::Dispatch::Intent(value)) => Ok(value),
                    None => Err(ApiError::new("unknown_action", "Unknown action")),
                }
            }
            Command::PreviewImage { id, max_edge } => {
                preview::render(&self.root, &self.get(id)?, max_edge)
            }
            Command::PreviewFile { id, max_edge } => {
                file_visual::render(&self.root, &self.get(id)?, max_edge)
            }
            Command::SetCaptureEnabled { enabled } => {
                self.capture_events.cancel();
                self.capture_enabled = enabled;
                #[cfg(windows)]
                {
                    self.clipboard_sequence = unsafe {
                        windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber()
                    };
                }
                Ok(serde_json::json!({"capture_enabled":enabled}))
            }
            Command::PollClipboard => self.poll_clipboard(),
            Command::Status => Ok(
                serde_json::json!({"cached_bytes":self.usage()?,"quota_bytes":self.quota,"capture_enabled":self.capture_enabled,"quota_policy":"reject_new","session_cleanup":"not_implemented","diagnostics":self.diagnostics.as_ref().map(|l|l.status())}),
            ),
            Command::List { limit } => {
                Ok(serde_json::json!({"events":storage::query_events(&self.db,"",limit,None)?}))
            }
            Command::Get { id } => Ok(serde_json::json!(self.get(id)?)),
            Command::IngestPath { path, source } => {
                self.check_ingest_enabled(&path.to_string_lossy())?;
                validate_source(&source)?;
                let path = fs::canonicalize(path)?;
                if path.starts_with(&self.root) {
                    return Err(ApiError::new(
                        "managed_source",
                        "Katran's managed files cannot be ingested as external references",
                    ));
                }
                let meta = fs::metadata(&path)?;
                if !meta.is_file() {
                    return Err(ApiError::new("invalid_argument", "Expected regular file"));
                }
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| ApiError::new("invalid_argument", "Non-Unicode filename"))?
                    .to_owned();
                let id = self.insert(&name, &source, &path, meta.len(), None)?;
                Ok(serde_json::json!(self.get(id)?))
            }
            Command::IngestBytes {
                name,
                bytes,
                source,
            } => {
                self.check_ingest_enabled(&name)?;
                validate_name(&name)?;
                validate_source(&source)?;
                let id = storage::ingest_bytes(
                    &mut self.db,
                    &self.root,
                    self.quota,
                    storage::ByteIngest {
                        name: &name,
                        source: &source,
                        bytes: &bytes,
                        origin: &self.ingest_origin,
                    },
                )?;
                Ok(serde_json::json!(self.get(id)?))
            }
            Command::Import { ids, destination } => {
                if ids.is_empty() || ids.len() > 1000 {
                    return Err(ApiError::new(
                        "invalid_argument",
                        "Expected 1..1000 event IDs",
                    ));
                }
                let destination = fs::canonicalize(destination)?;
                if !destination.is_dir() {
                    return Err(ApiError::new(
                        "invalid_argument",
                        "Destination must be an existing directory",
                    ));
                }
                // Validate all IDs before starting. Individual copy failures are
                // returned explicitly; a batch is not an atomic filesystem transaction.
                let events = ids
                    .into_iter()
                    .map(|id| self.get(id))
                    .collect::<Result<Vec<_>>>()?;
                let results: Vec<_> = events
                    .into_iter()
                    .map(|event| {
                        let result = export(&event, &destination);
                        match result {
                            Ok(path) => serde_json::json!({"id":event.id,"ok":true,"path":path}),
                            Err(error) => {
                                serde_json::json!({"id":event.id,"ok":false,"error":error})
                            }
                        }
                    })
                    .collect();
                Ok(serde_json::json!({"items":results,"atomic":false}))
            }
        }
    }
    fn insert(
        &self,
        name: &str,
        source: &str,
        path: &Path,
        size: u64,
        hash: Option<&str>,
    ) -> Result<i64> {
        let path = path
            .to_str()
            .ok_or_else(|| ApiError::new("invalid_argument", "Non-Unicode path"))?;
        let reference_hash = if hash.is_none() {
            Some(preview::content_hash(Path::new(path))?)
        } else {
            None
        };
        self.db.execute("INSERT INTO events(detected_at_ms,source,name,path,size,blob_hash,origin_json,reference_hash) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", params![now_ms(),source,name,path,size,hash,serde_json::to_string(&self.ingest_origin).unwrap(),reference_hash])?;
        let id = self.db.last_insert_rowid();
        if hash.is_none() {
            let modified = fs::metadata(path)?
                .modified()
                .ok()
                .and_then(sorting::modified_ms);
            self.db.execute(
                "UPDATE events SET modified_at_ms=?1 WHERE id=?2",
                params![modified, id],
            )?;
        }
        classification_runtime::enqueue(&self.db, id)?;
        Ok(id)
    }
    fn preview_external(&self, id: i64) -> Result<serde_json::Value> {
        let launcher = self
            .external_preview
            .lock()
            .map_err(|_| ApiError::new("quicklook_busy", "Preview launcher lock poisoned"))?;
        quicklook::preview(&self.get(id)?, launcher.as_ref())
    }
    fn copy_notion_page_fields(
        &self,
        pages: &[api::NotionPageFields],
    ) -> Result<serde_json::Value> {
        use std::fmt::Write;
        if !(1..=text_fragments::MAX_ITEMS).contains(&pages.len()) {
            return Err(ApiError::new(
                "invalid_argument",
                "Select at least one Notion page",
            ));
        }
        let mut text = String::new();
        for (index, page) in pages.iter().enumerate() {
            if page.title.len() > 8192 || page.fields.len() > 128 {
                return Err(ApiError::new(
                    "invalid_argument",
                    "Notion fields exceed export limits",
                ));
            }
            if index != 0 {
                text.push('\n');
            }
            let _ = writeln!(text, "{}", page.title);
            for (name, value) in &page.fields {
                if name.len() > 4096 || value.len() > 16384 {
                    return Err(ApiError::new(
                        "invalid_argument",
                        "Notion field exceeds export limits",
                    ));
                }
                let _ = writeln!(text, "{name}: {value}");
                if text.len() > text_fragments::MAX_MERGED_BYTES {
                    return Err(ApiError::new(
                        "invalid_argument",
                        "Notion fields exceed export limits",
                    ));
                }
            }
        }
        if text.len() > text_fragments::MAX_MERGED_BYTES {
            return Err(ApiError::new(
                "invalid_argument",
                "Notion fields exceed export limits",
            ));
        }
        let sequence = self
            .text_clipboard
            .lock()
            .map_err(|_| ApiError::new("clipboard_error", "Text clipboard lock poisoned"))?
            .write(&text)?;
        Ok(
            serde_json::json!({"text_copied":true,"count":pages.len(),"clipboard_sequence":sequence}),
        )
    }

    fn open_shelf_preview(&mut self) -> Result<serde_json::Value> {
        let mut draft = serde_json::Value::Null;
        if let Some(id) = self.interaction.cursor
            && !notion::is_folder_page_id(id)
        {
            let event = self.get(id)?;
            if !file_types::has_internal_preview(&event) {
                return self.preview_external(event.id);
            }
            draft = self.text_draft_on_preview(&event);
        }
        self.interaction.set_preview(self.interaction.cursor);
        let mut state = serde_json::json!(self.interaction);
        if let Some(draft) = draft.as_object() {
            state
                .as_object_mut()
                .expect("interaction object")
                .extend(draft.clone());
        }
        Ok(state)
    }

    fn get(&self, id: i64) -> Result<Event> {
        if notion::is_folder_page_id(id) {
            return Err(ApiError::new(
                "notion_remote_page",
                "Notion pages are remote and read-only",
            ));
        }
        if pods::is_emoji_id(id) {
            return pods::emoji_event(id);
        }
        if desktop_projection::is_desktop_id(id) {
            Ok(desktop_projection::get(&self.root, id)?.0)
        } else if pages::is_id(id) {
            self.pages.borrow().get(id)
        } else if id < 0 {
            self.work_folder.get(id)
        } else {
            storage::get_event(&self.db, id)
        }
    }
}
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
fn validate_source(source: &str) -> Result<()> {
    if source.trim().is_empty() || source.len() > 256 {
        return Err(ApiError::new(
            "invalid_argument",
            "source must contain 1..256 bytes",
        ));
    }
    Ok(())
}
fn validate_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 200
        || name
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
        || name.ends_with([' ', '.'])
        || name == "."
        || name == ".."
    {
        return Err(ApiError::new(
            "invalid_argument",
            "Expected a safe plain filename",
        ));
    }
    let base = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ]
    .contains(&base.as_str())
    {
        return Err(ApiError::new(
            "invalid_argument",
            "Reserved Windows filename",
        ));
    }
    Ok(())
}
pub(crate) fn export(event: &Event, destination: &Path) -> Result<PathBuf> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    validate_name(&event.name)?;
    let expected = event
        .revision
        .strip_prefix("ref:")
        .or_else(|| event.revision.strip_prefix("blob:"))
        .ok_or_else(|| {
            ApiError::new("source_changed", "Object has no recorded content identity")
        })?;
    let mut source = fs::File::open(&event.path)?;
    let stem = Path::new(&event.name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("object");
    let ext = Path::new(&event.name).extension().and_then(|s| s.to_str());
    for n in 0..10000 {
        let name = if n == 0 {
            event.name.clone()
        } else {
            format!(
                "{stem} ({n}){}",
                ext.map(|s| format!(".{s}")).unwrap_or_default()
            )
        };
        let path = destination.join(name);
        let mut output = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        };
        let result = (|| -> Result<()> {
            let mut digest = Sha256::new();
            let mut buffer = [0u8; 65536];
            loop {
                let n = source.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                output.write_all(&buffer[..n])?;
                digest.update(&buffer[..n]);
            }
            if format!("{:x}", digest.finalize()) != expected {
                return Err(ApiError::new(
                    "source_changed",
                    "Source contents changed since this arrival",
                ));
            }
            output.sync_all()?;
            Ok(())
        })();
        drop(output);
        if let Err(e) = result {
            let _ = fs::remove_file(&path);
            return Err(e);
        }
        return Ok(path);
    }
    Err(ApiError::new("name_conflict", "No free destination name"))
}
