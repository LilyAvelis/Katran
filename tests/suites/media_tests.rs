//! Media and preview APIs, codecs, and optional runtime probes.

#[path = "../common/source_api.rs"]
mod source_api;

fn require_ffmpeg() {
    for tool in ["ffmpeg", "ffprobe"] {
        assert!(
            std::process::Command::new(tool)
                .arg("-version")
                .output()
                .is_ok_and(|output| output.status.success()),
            "{tool} must be available and executable in PATH for this media smoke test"
        );
    }
    assert_eq!(
        katran::media_runtime::status()["available"],
        true,
        "Katran must be able to find both media tools"
    );
}

#[path = "../ai_components_api.rs"]
mod ai_components_api;
#[path = "../audio_extract_api.rs"]
mod audio_extract_api;
#[path = "../emoji_ai_api.rs"]
mod emoji_ai_api;
#[path = "../emoji_fonts_api.rs"]
mod emoji_fonts_api;
#[path = "../emoji_render.rs"]
mod emoji_render;
#[path = "../file_visual.rs"]
mod file_visual;
#[path = "../folder_semantic_api.rs"]
mod folder_semantic_api;
#[path = "../folder_semantic_local_probe.rs"]
mod folder_semantic_local_probe;
#[path = "../google_lens.rs"]
mod google_lens;
#[path = "../image_collection_api.rs"]
mod image_collection_api;
#[path = "../image_translate_api.rs"]
mod image_translate_api;
#[path = "../image_upscale_api.rs"]
mod image_upscale_api;
#[path = "../media_capture_api.rs"]
mod media_capture_api;
#[path = "../media_collection_api.rs"]
mod media_collection_api;
#[path = "../media_playback_api.rs"]
mod media_playback_api;
#[path = "../media_playback_policy.rs"]
mod media_playback_policy;
#[path = "../media_runtime.rs"]
mod media_runtime;
#[path = "../preview_cache.rs"]
mod preview_cache;
#[path = "../preview_navigation.rs"]
mod preview_navigation;
#[path = "../preview_zoom.rs"]
mod preview_zoom;
#[path = "../quicklook.rs"]
mod quicklook;
#[path = "../quicklook_dispatch.rs"]
mod quicklook_dispatch;
#[path = "../quicklook_process.rs"]
mod quicklook_process;
#[path = "../video_background_api.rs"]
mod video_background_api;
#[path = "../video_backgrounds.rs"]
mod video_backgrounds;
#[path = "../wallpaper_desktop_api.rs"]
mod wallpaper_desktop_api;
#[path = "../wallpaper_engine_api.rs"]
mod wallpaper_engine_api;
